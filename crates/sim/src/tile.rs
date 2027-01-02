pub type MaterialId = u16;

pub mod material {
    use super::MaterialId;

    pub const AIR: MaterialId = 0;
    pub const SOIL: MaterialId = 1;
    pub const STONE: MaterialId = 2;
    pub const ORE: MaterialId = 3;
    /// Goods only, never a tile.
    pub const FOOD: MaterialId = 4;
    pub const DRINK: MaterialId = 5;
    pub const BLOCK: MaterialId = 6;
    pub const METAL: MaterialId = 7;
    pub const WOOD: MaterialId = 8;
    pub const CARCASS: MaterialId = 9;
    pub const MEAT: MaterialId = 10;
    /// Smoked meat, which does not rot.
    pub const CURED: MaterialId = 11;
    pub const SUNROOT: MaterialId = 12;
    pub const DIMCAP: MaterialId = 13;
    pub const SUNROOT_SEED: MaterialId = 14;
    pub const DIMCAP_SEED: MaterialId = 15;
    /// Cooked at a kitchen.
    pub const MEAL: MaterialId = 16;
    /// Brewed from crops, drunk like drink.
    pub const BREW: MaterialId = 17;
    pub const WATER: MaterialId = 18;
    // Crops from the farm picker. A harvest leaves the crop and three seeds.
    /// Milled to flour, cooked into meals or brewed.
    pub const GOLDGRAIN: MaterialId = 73;
    /// Woven into cloth at a loom.
    pub const FLAX: MaterialId = 74;
    /// Brewed.
    pub const HOPVINE: MaterialId = 75;
    /// A cave crop, eaten as it is or cooked into meals.
    pub const MIRECAP: MaterialId = 76;
    /// A cave crop, brewed.
    pub const PALEMALT: MaterialId = 77;
    /// A cave crop, woven into cloth at a loom.
    pub const SILKCAP: MaterialId = 94;
    pub const GOLDGRAIN_SEED: MaterialId = 78;
    pub const FLAX_SEED: MaterialId = 79;
    pub const HOPVINE_SEED: MaterialId = 80;
    pub const MIRECAP_SEED: MaterialId = 81;
    pub const PALEMALT_SEED: MaterialId = 82;
    pub const SILKCAP_SEED: MaterialId = 95;
    // The kitchen's better meals. `MEAL` is the basic one.
    /// Cooked from three base ingredients; lifts mood a little.
    pub const GOOD_MEAL: MaterialId = 83;
    /// Cooked from four base ingredients of at least two kinds.
    pub const FINE_MEAL: MaterialId = 84;
    /// Cooked from six base ingredients of at least three kinds.
    pub const EXTRAVAGANT_MEAL: MaterialId = 85;
    /// A kitchen recipe's input only, never goods: any of [`BASE_FOODS`].
    pub const BASE_FOOD: MaterialId = 86;
    /// Every meal, worst first.
    pub const MEALS: [MaterialId; 4] = [MEAL, GOOD_MEAL, FINE_MEAL, EXTRAVAGANT_MEAL];
    /// The raw foods any meal can be cooked from. Cured meat is kept for
    /// stores, so it is not here.
    pub const BASE_FOODS: [MaterialId; 10] = [
        SUNROOT, DIMCAP, MIRECAP, GOLDGRAIN, MEAT, MILK, EGGS, BERRIES, APPLES, PEARS,
    ];

    pub fn is_base_food(m: MaterialId) -> bool {
        BASE_FOODS.contains(&m)
    }

    /// The group a base food is of (root, grain, mushroom, meat, dairy, egg
    /// or fruit), numbered from 1; 0 for anything else. The kinds a fine
    /// or extravagant meal asks for are groups, not materials.
    pub fn food_group(m: MaterialId) -> u8 {
        match m {
            SUNROOT => 1,
            GOLDGRAIN => 2,
            DIMCAP | MIRECAP => 3,
            MEAT => 4,
            MILK => 5,
            EGGS => 6,
            BERRIES | APPLES | PEARS => 7,
            _ => 0,
        }
    }

    /// The number of food groups among `BASE_FOODS`.
    pub const FOOD_GROUPS: usize = 7;

    /// How good a meal is, 1 for basic up to 4; 0 for anything else.
    pub fn meal_tier(m: MaterialId) -> u8 {
        MEALS
            .iter()
            .position(|&t| t == m)
            .map_or(0, |i| i as u8 + 1)
    }

    // Layer stones. Dug, they give plain stone.
    pub const SANDSTONE: MaterialId = 19;
    pub const LIMESTONE: MaterialId = 20;
    pub const SHALE: MaterialId = 21;
    pub const SLATE: MaterialId = 22;
    pub const QUARTZITE: MaterialId = 23;
    pub const GRANITE: MaterialId = 24;
    pub const BASALT: MaterialId = 25;
    // Fine stones, kept whole when dug.
    pub const ALABASTER: MaterialId = 26;
    pub const MARBLE: MaterialId = 27;
    pub const OBSIDIAN: MaterialId = 28;
    // Common metal ores. Dug, they give ore for the smelter.
    pub const COPPER_ORE: MaterialId = 29;
    pub const TIN_ORE: MaterialId = 30;
    pub const IRON_ORE: MaterialId = 31;
    // Precious metals, kept whole when dug.
    pub const SILVER: MaterialId = 32;
    pub const GOLD: MaterialId = 33;
    /// The most precious metal, in small pockets near the bottom.
    pub const SYLUVEL: MaterialId = 34;
    // Gems, kept whole when dug.
    pub const AMETHYST: MaterialId = 35;
    pub const GARNET: MaterialId = 36;
    pub const SAPPHIRE: MaterialId = 37;
    pub const RUBY: MaterialId = 38;
    pub const DIAMOND: MaterialId = 39;
    /// Picked from wild berry bushes, eaten as they are.
    pub const BERRIES: MaterialId = 40;
    /// Fruit fallen from a tree, eaten as it is.
    pub const APPLES: MaterialId = 41;
    pub const PEARS: MaterialId = 42;
    /// A rock floor water has stood on, soft enough to farm.
    pub const MUD: MaterialId = 43;
    /// Stalks left from a harvest, fed to tame animals.
    pub const HAY: MaterialId = 44;
    /// Milked from a tame animal; cooks into meals.
    pub const MILK: MaterialId = 45;
    /// Sheared from a tame animal. A loom weaves it into cloth.
    pub const WOOL: MaterialId = 46;
    /// Laid by tame animals in a pasture; cooks into meals.
    pub const EGGS: MaterialId = 47;
    /// Left by a butchered carcass; a tannery cures it into leather.
    pub const HIDE: MaterialId = 48;
    /// Woven from wool at a loom.
    pub const CLOTH: MaterialId = 49;
    /// Cured from hide at a tannery.
    pub const LEATHER: MaterialId = 50;
    /// The frozen surface of a lake: a floor, drunk from like water.
    pub const ICE: MaterialId = 51;
    // Cavern floors, from the upper layer down. Soil in kind, so a miner
    // can farm them, and the material says which layer a breach found.
    pub const CAVERN_UPPER: MaterialId = 52;
    pub const CAVERN_MIDDLE: MaterialId = 53;
    pub const CAVERN_LOWER: MaterialId = 54;
    /// The sealed marker layer under the magma sea: the deep realm's floor.
    /// It cannot be dug.
    pub const DEEP_ROCK: MaterialId = 55;
    /// Pressed from hay or wood at a scriptorium.
    pub const PAPER: MaterialId = 56;
    /// Scraped from a hide at a scriptorium.
    pub const PARCHMENT: MaterialId = 57;
    /// Boiled from wood soot at a scriptorium.
    pub const INK: MaterialId = 58;
    /// Stitched from leather at a scriptorium; holds a book together.
    pub const BINDING: MaterialId = 59;
    /// Milled from sunroot at a millstone or quern.
    pub const FLOUR: MaterialId = 70;
    /// Sawn from wood at a saw.
    pub const PLANKS: MaterialId = 71;
    /// Boiled from berries or dimcap in a kitchen; doctors ease the rot with it.
    pub const MEDICINE: MaterialId = 72;
    // Bars the smelter makes from one kind of ore. METAL is the bar of
    // mixed or unnamed ore.
    pub const COPPER_BAR: MaterialId = 60;
    pub const TIN_BAR: MaterialId = 61;
    pub const IRON_BAR: MaterialId = 62;
    /// Copper and tin smelted together.
    pub const BRONZE_BAR: MaterialId = 63;
    /// Iron smelted with charcoal.
    pub const STEEL_BAR: MaterialId = 64;
    /// Burned from wood at a smelter.
    pub const CHARCOAL: MaterialId = 65;
    // Wood of one kind of tree. WOOD is wood of no kind.
    pub const OAK: MaterialId = 87;
    pub const BIRCH: MaterialId = 88;
    pub const PINE: MaterialId = 89;
    pub const WILLOW: MaterialId = 90;
    pub const FUNGUS_WOOD: MaterialId = 91;
    pub const APPLEWOOD: MaterialId = 92;
    pub const PEARWOOD: MaterialId = 93;
    pub const WOOD_KINDS: [MaterialId; 7] =
        [OAK, BIRCH, PINE, WILLOW, FUNGUS_WOOD, APPLEWOOD, PEARWOOD];
    // Planks of a wood kind are 129 to 135, see `planks_of`.
    /// Left by a butchered carcass, or by one that rotted away.
    pub const BONE: MaterialId = 136;
    /// Cut from bone by a carpenter, to sell or to keep.
    pub const BONE_CARVING: MaterialId = 137;
    /// The bone of a great beast of no known kind, and the class of them all.
    pub const BEAST_BONE: MaterialId = 138;
    pub const WYRM_BONE: MaterialId = 139;
    pub const GIANT_BONE: MaterialId = 140;
    pub const ROC_BONE: MaterialId = 141;
    pub const HYDRA_BONE: MaterialId = 142;
    pub const TITAN_BONE: MaterialId = 143;
    pub const BEAST_CARVING: MaterialId = 144;
    /// The bones of each kind of great beast.
    pub const BEAST_BONES: [MaterialId; 6] = [
        BEAST_BONE, WYRM_BONE, GIANT_BONE, ROC_BONE, HYDRA_BONE, TITAN_BONE,
    ];

    /// The planks of a kind of wood are its id plus this; plain wood saws
    /// plain `PLANKS`.
    const PLANK_OFFSET: MaterialId = 42;

    /// The planks sawn from wood `m`.
    pub fn planks_of(m: MaterialId) -> MaterialId {
        if WOOD_KINDS.contains(&m) {
            m + PLANK_OFFSET
        } else {
            PLANKS
        }
    }

    /// The kind of wood `m` is, as a log or as planks.
    pub fn wood_kind(m: MaterialId) -> Option<MaterialId> {
        let log = if m >= OAK + PLANK_OFFSET {
            m - PLANK_OFFSET
        } else {
            m
        };
        WOOD_KINDS.contains(&log).then_some(log)
    }

    // Gems cut at a jeweler's workshop, one unit from one rough gem. The
    // plain id is the class that recipes and stock use; a cut gem carries
    // what it was cut from and how well in its id, [`CUTS`] ids a gem.
    pub const CUT_GEM: MaterialId = 150;
    /// A recipe's input only, never goods: any rough gem.
    pub const GEM: MaterialId = 166;
    /// The rough gems, in the order of their ids.
    pub const GEMS: [MaterialId; 5] = [AMETHYST, GARNET, SAPPHIRE, RUBY, DIAMOND];
    /// How many ways a gem can be cut: well, finely, flawlessly.
    pub const CUTS: u16 = 3;

    /// The gem cut from rough `m`, `cut` from 0 up to [`CUTS`].
    pub const fn cut_of(m: MaterialId, cut: u16) -> MaterialId {
        let cut = if cut < CUTS { cut } else { CUTS - 1 };
        let mut i = 0;
        while i < GEMS.len() {
            if GEMS[i] == m {
                return CUT_GEM + 1 + i as u16 * CUTS + cut;
            }
            i += 1;
        }
        CUT_GEM
    }

    /// The rough gem cut gem `m` was cut from, and how well.
    pub fn cut_gem(m: MaterialId) -> Option<(MaterialId, u16)> {
        let n = m.checked_sub(CUT_GEM + 1)?;
        let gem = GEMS.get(usize::from(n / CUTS))?;
        Some((*gem, n % CUTS))
    }

    /// What a dead demon falls apart into, and the class of every ash. It
    /// is set like a cut gem and found nowhere else.
    pub const DEMON_ASH: MaterialId = 167;
    /// How many kinds of ash there are, one for each thing a demon is made
    /// of. Their ids follow the plain one.
    pub const ASHES: u16 = 10;

    /// The `n`th kind of ash, from 0 up to [`ASHES`].
    pub const fn ash_of(n: u16) -> MaterialId {
        assert!(n < ASHES);
        DEMON_ASH + 1 + n
    }

    /// Which kind of demon ash `m` is.
    pub fn ash_kind(m: MaterialId) -> Option<u16> {
        m.checked_sub(DEMON_ASH + 1).filter(|&n| n < ASHES)
    }

    pub fn is_rough_gem(m: MaterialId) -> bool {
        GEMS.contains(&m)
    }

    // Coins struck at the forge, one unit from one bar. The plain ids are
    // the classes that recipes, stock and filters use; struck coins carry
    // who struck them in the id, [`COIN_METALS`] ids for each stamp.
    pub const COPPER_COINS: MaterialId = 200;
    pub const SILVER_COINS: MaterialId = 201;
    pub const GOLD_COINS: MaterialId = 202;
    pub const SYLUVEL_COINS: MaterialId = 203;
    /// What each coin is struck from, in the order of the coin ids.
    pub const COIN_METALS: [MaterialId; 4] = [COPPER_BAR, SILVER, GOLD, SYLUVEL];

    pub fn is_coins(m: MaterialId) -> bool {
        m >= COPPER_COINS
    }

    /// The metal coins `m` are struck from.
    pub fn coin_metal(m: MaterialId) -> Option<MaterialId> {
        let i = m.checked_sub(COPPER_COINS)?;
        Some(COIN_METALS[usize::from(i) % COIN_METALS.len()])
    }

    /// Coins of the metal of `m` with the stamp numbered `stamp`; 0 is none.
    pub fn stamped(m: MaterialId, stamp: u16) -> MaterialId {
        class(m) + stamp * COIN_METALS.len() as u16
    }

    /// The number of the stamp on coins `m`; 0 for none.
    pub fn coin_stamp(m: MaterialId) -> u16 {
        m.saturating_sub(COPPER_COINS) / COIN_METALS.len() as u16
    }

    /// Blocks cut from a stone are `BLOCK_BASE` plus the stone's id; plain
    /// stone cuts plain `BLOCK`.
    pub const BLOCK_BASE: MaterialId = 100;
    /// The cavern floors, shallowest first.
    pub const CAVERN_FLOORS: [MaterialId; 3] = [CAVERN_UPPER, CAVERN_MIDDLE, CAVERN_LOWER];

    /// The cavern layer (0 the shallowest) a floor material belongs to.
    pub fn cavern_layer(m: MaterialId) -> Option<usize> {
        CAVERN_FLOORS.iter().position(|&f| f == m)
    }

    /// What a material is, for digging, drawing and stock.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Kind {
        Air,
        Soil,
        Stone,
        FineStone,
        Ore,
        Precious,
        Gem,
        Water,
        /// Goods only, never a tile.
        Goods,
    }

    pub fn kind(m: MaterialId) -> Kind {
        match m {
            AIR => Kind::Air,
            SOIL | MUD | CAVERN_UPPER | CAVERN_MIDDLE | CAVERN_LOWER => Kind::Soil,
            STONE | SANDSTONE | LIMESTONE | SHALE | SLATE | QUARTZITE | GRANITE | BASALT => {
                Kind::Stone
            }
            ALABASTER | MARBLE | OBSIDIAN => Kind::FineStone,
            ORE | COPPER_ORE | TIN_ORE | IRON_ORE => Kind::Ore,
            SILVER | GOLD | SYLUVEL => Kind::Precious,
            AMETHYST | GARNET | SAPPHIRE | RUBY | DIAMOND => Kind::Gem,
            WATER => Kind::Water,
            _ => Kind::Goods,
        }
    }

    /// The goods a dug wall of `m` gives, if any. Layer stones and common
    /// ores give plain stone and ore, which every recipe takes; the rare
    /// finds keep their own material.
    pub fn dug(m: MaterialId) -> Option<MaterialId> {
        match kind(m) {
            Kind::Stone | Kind::FineStone | Kind::Ore | Kind::Precious | Kind::Gem => Some(m),
            _ if m == BLOCK => Some(BLOCK),
            _ => None,
        }
    }

    /// The stone a block was cut from; plain stone for plain blocks.
    pub fn block_stone(m: MaterialId) -> Option<MaterialId> {
        if m == BLOCK {
            return Some(STONE);
        }
        let stone = m.checked_sub(BLOCK_BASE)?;
        matches!(kind(stone), Kind::Stone | Kind::FineStone).then_some(stone)
    }

    /// The block cut from stone `m`.
    pub fn block_of(m: MaterialId) -> MaterialId {
        if m != STONE && matches!(kind(m), Kind::Stone | Kind::FineStone) {
            BLOCK_BASE + m
        } else {
            BLOCK
        }
    }

    /// The bar smelted from ore `m`; plain metal when the ore is unnamed.
    pub fn bar_of(m: MaterialId) -> MaterialId {
        match m {
            COPPER_ORE => COPPER_BAR,
            TIN_ORE => TIN_BAR,
            IRON_ORE => IRON_BAR,
            _ => METAL,
        }
    }

    /// Whether `m` is a bar of metal, named or not.
    pub fn is_bar(m: MaterialId) -> bool {
        matches!(
            m,
            METAL | COPPER_BAR | TIN_BAR | IRON_BAR | BRONZE_BAR | STEEL_BAR
        )
    }

    /// The building and crafting class a specific material counts as: the
    /// one the costs and recipes name. Anything else is its own class.
    pub fn class(m: MaterialId) -> MaterialId {
        if let Some(wood) = wood_kind(m) {
            if wood == m { WOOD } else { PLANKS }
        } else if is_bar(m) {
            METAL
        } else if BEAST_BONES.contains(&m) {
            BEAST_BONE
        } else if block_stone(m).is_some() {
            BLOCK
        } else if cut_gem(m).is_some() {
            CUT_GEM
        } else if ash_kind(m).is_some() {
            DEMON_ASH
        } else if is_coins(m) {
            COPPER_COINS + (m - COPPER_COINS) % COIN_METALS.len() as u16
        } else {
            match kind(m) {
                Kind::Stone | Kind::FineStone => STONE,
                Kind::Ore => ORE,
                _ => m,
            }
        }
    }

    /// Whether goods of `have` answer to a request or filter for `want`:
    /// the same material, or `want` is a class `have` belongs to.
    pub fn matches(want: MaterialId, have: MaterialId) -> bool {
        want == have
            || (is_coins(want) && want == class(have))
            || (want == class(have)
                && matches!(
                    want,
                    STONE | ORE | BLOCK | METAL | WOOD | PLANKS | BEAST_BONE | CUT_GEM | DEMON_ASH
                ))
            || (want == CUT_GEM && ash_kind(have).is_some())
            || (want == GEM && is_rough_gem(have))
            || (want == BASE_FOOD && is_base_food(have))
    }

    /// What the floor, stair or ramp dug out of a wall of `m` is made of:
    /// a vein dug out leaves plain stone behind.
    pub fn left(m: MaterialId) -> MaterialId {
        if is_vein(m) { STONE } else { m }
    }

    /// How hard a built or natural thing of `m` is to break, from 1 (soil)
    /// up: soil, wood, plain stone, blocks, hard stone, metal, syluvel.
    /// Sets hit points and how long siege diggers take over a wall.
    pub fn sturdiness(m: MaterialId) -> u32 {
        if let Some(stone) = block_stone(m).filter(|_| m != BLOCK) {
            return sturdiness(stone).max(sturdiness(BLOCK));
        }
        match m {
            COPPER_BAR | TIN_BAR => 6,
            IRON_BAR | BRONZE_BAR => 7,
            STEEL_BAR => 8,
            SOIL | MUD | CAVERN_UPPER | CAVERN_MIDDLE | CAVERN_LOWER => 1,
            _ if matches!(class(m), WOOD | PLANKS) => 2,
            STONE | ORE | SANDSTONE | LIMESTONE | SHALE | SLATE | ALABASTER => 3,
            COPPER_ORE | TIN_ORE | MARBLE | BLOCK => 4,
            QUARTZITE | GRANITE | BASALT | IRON_ORE | OBSIDIAN => 5,
            SILVER | GOLD => 6,
            AMETHYST | GARNET | SAPPHIRE | RUBY | DIAMOND | METAL => 7,
            SYLUVEL => 9,
            DEEP_ROCK => 10,
            _ => 1,
        }
    }

    /// Hit points of a wall or door of `m` when attackers bash it.
    pub fn hit_points(m: MaterialId) -> u32 {
        sturdiness(m) * HIT_POINTS_PER_STURDINESS
    }

    pub const HIT_POINTS_PER_STURDINESS: u32 = 20;

    /// Digging turns a siege takes to dig through `m`: a turn for every
    /// three of sturdiness, rounded up, so soil, wood and common stone
    /// take one and deep rock four.
    pub fn dig_turns(m: MaterialId) -> u32 {
        sturdiness(m).div_ceil(3).max(1)
    }

    /// What a built floor or piece of furniture of `m` adds to a room's
    /// value: low for soil, wood and plain stone, more for blocks, fine
    /// stone and metal, most for gems and the rare metals.
    pub fn finish(m: MaterialId) -> u32 {
        if let Some(stone) = block_stone(m).filter(|_| m != BLOCK) {
            return finish(stone).max(finish(BLOCK));
        }
        match m {
            COPPER_BAR | TIN_BAR | IRON_BAR | BRONZE_BAR | STEEL_BAR => 4,
            SOIL | MUD | STONE | ORE | SANDSTONE | LIMESTONE | SHALE | SLATE => 1,
            _ if matches!(class(m), WOOD | PLANKS) => 2,
            COPPER_ORE | TIN_ORE | IRON_ORE | QUARTZITE | GRANITE | BASALT => 2,
            BLOCK => 3,
            ALABASTER | MARBLE | OBSIDIAN => 4,
            METAL => 5,
            SILVER | GOLD => 6,
            AMETHYST | GARNET | SAPPHIRE | RUBY | DIAMOND => 7,
            SYLUVEL => 8,
            _ => 1,
        }
    }

    /// Natural rock: stone, fine stone, ores, metals and gems.
    pub fn is_rock(m: MaterialId) -> bool {
        matches!(
            kind(m),
            Kind::Stone | Kind::FineStone | Kind::Ore | Kind::Precious | Kind::Gem
        )
    }

    /// Worth following when digging: ores, metals and gems.
    pub fn is_vein(m: MaterialId) -> bool {
        matches!(kind(m), Kind::Ore | Kind::Precious | Kind::Gem)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum Shape {
    #[default]
    Open = 0,
    Wall = 1,
    Floor = 2,
    Stair = 3,
    /// Slope up to the next z-level. Walkers step from a ramp onto the
    /// walkable tile one level up and one tile over.
    Ramp = 4,
    /// Standing water. Nothing walks, digs or builds on it, and it hides
    /// what lies under it.
    Liquid = 5,
}

impl Shape {
    fn from_bits(bits: u32) -> Shape {
        match bits {
            1 => Shape::Wall,
            2 => Shape::Floor,
            3 => Shape::Stair,
            4 => Shape::Ramp,
            5 => Shape::Liquid,
            _ => Shape::Open,
        }
    }
}

const MATERIAL_BITS: u32 = 12;
const MATERIAL_MASK: u32 = (1 << MATERIAL_BITS) - 1;
const SHAPE_SHIFT: u32 = MATERIAL_BITS;
const SHAPE_MASK: u32 = 0xF;
const DESIGNATED: u32 = 1 << 16;
const REVEALED: u32 = 1 << 17;
const AQUIFER: u32 = 1 << 18;
const AQUIFER_HEAVY: u32 = 1 << 19;
const BLOCKED: u32 = 1 << 20;
const LIFT: u32 = 1 << 21;
const BUILT: u32 = 1 << 22;

/// One map cell packed into a `u32`: material (12 bits), shape (4 bits), flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Tile(u32);

impl Tile {
    pub fn new(material: MaterialId, shape: Shape) -> Tile {
        debug_assert!(u32::from(material) <= MATERIAL_MASK);
        Tile((u32::from(material) & MATERIAL_MASK) | ((shape as u32) << SHAPE_SHIFT))
    }

    pub fn material(self) -> MaterialId {
        (self.0 & MATERIAL_MASK) as MaterialId
    }

    pub fn shape(self) -> Shape {
        Shape::from_bits((self.0 >> SHAPE_SHIFT) & SHAPE_MASK)
    }

    pub fn with_shape(self, shape: Shape) -> Tile {
        Tile((self.0 & !(SHAPE_MASK << SHAPE_SHIFT)) | ((shape as u32) << SHAPE_SHIFT))
    }

    pub fn designated(self) -> bool {
        self.0 & DESIGNATED != 0
    }

    pub fn with_designated(self, on: bool) -> Tile {
        if on {
            Tile(self.0 | DESIGNATED)
        } else {
            Tile(self.0 & !DESIGNATED)
        }
    }

    /// Whether the player has seen this tile. Unrevealed rock is drawn as
    /// unknown, so ore and caves are found by digging.
    pub fn revealed(self) -> bool {
        self.0 & REVEALED != 0
    }

    pub fn with_revealed(self, on: bool) -> Tile {
        if on {
            Tile(self.0 | REVEALED)
        } else {
            Tile(self.0 & !REVEALED)
        }
    }

    /// Whether this rock holds water that seeps in when it is dug out.
    pub fn aquifer(self) -> crate::Aquifer {
        match (self.0 & AQUIFER != 0, self.0 & AQUIFER_HEAVY != 0) {
            (false, _) => crate::Aquifer::None,
            (true, false) => crate::Aquifer::Light,
            (true, true) => crate::Aquifer::Heavy,
        }
    }

    pub fn with_aquifer(self, kind: crate::Aquifer) -> Tile {
        let cleared = self.0 & !(AQUIFER | AQUIFER_HEAVY);
        Tile(match kind {
            crate::Aquifer::None => cleared,
            crate::Aquifer::Light => cleared | AQUIFER,
            crate::Aquifer::Heavy => cleared | AQUIFER | AQUIFER_HEAVY,
        })
    }

    /// Light passes through it to the tile below.
    pub fn see_through_down(self) -> bool {
        matches!(self.shape(), Shape::Open | Shape::Stair)
    }

    /// Whether a shut door, hatch or grate bars the tile to walkers.
    pub fn blocked(self) -> bool {
        self.0 & BLOCKED != 0
    }

    pub fn with_blocked(self, on: bool) -> Tile {
        if on {
            Tile(self.0 | BLOCKED)
        } else {
            Tile(self.0 & !BLOCKED)
        }
    }

    /// Whether a running lift stands here, joining the level above and
    /// below when they have one too. See `world::carts`.
    pub fn lift(self) -> bool {
        self.0 & LIFT != 0
    }

    pub fn with_lift(self, on: bool) -> Tile {
        if on {
            Tile(self.0 | LIFT)
        } else {
            Tile(self.0 & !LIFT)
        }
    }

    /// A wall builders put up, as against rock that was always there.
    pub fn built(self) -> bool {
        self.0 & BUILT != 0
    }

    pub fn with_built(self, on: bool) -> Tile {
        if on {
            Tile(self.0 | BUILT)
        } else {
            Tile(self.0 & !BUILT)
        }
    }

    pub fn walkable(self) -> bool {
        matches!(self.shape(), Shape::Floor | Shape::Stair | Shape::Ramp) && !self.blocked()
    }

    pub fn bits(self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes through every id `tile.rs` names, so one added later that
    /// lands on a wood or its planks is caught.
    #[test]
    fn no_wood_or_plank_id_is_anything_else() {
        let woods: Vec<MaterialId> = material::WOOD_KINDS
            .iter()
            .flat_map(|&m| [m, material::planks_of(m)])
            .collect();
        let named: Vec<(&str, MaterialId)> = include_str!("tile.rs")
            .lines()
            .filter_map(|line| {
                let line = line.trim().strip_prefix("pub const ")?;
                let (name, rest) = line.split_once(": MaterialId = ")?;
                Some((name, rest.strip_suffix(';')?.parse().ok()?))
            })
            .collect();
        for name in [
            "STONE",
            "GRANITE",
            "DIAMOND",
            "FLAX_SEED",
            "PEARWOOD",
            "EXTRAVAGANT_MEAL",
        ] {
            assert!(named.iter().any(|&(n, _)| n == name), "{name} not read");
        }
        for (i, &wood) in woods.iter().enumerate() {
            assert!(!woods[..i].contains(&wood), "{wood} twice");
            let taken: Vec<_> = named.iter().filter(|&&(_, m)| m == wood).collect();
            // A kind's log is named; its planks are not.
            let own = usize::from(material::WOOD_KINDS.contains(&wood));
            assert_eq!(taken.len(), own, "{wood}: {taken:?}");
            assert_eq!(material::block_stone(wood), None, "{wood}");
            assert!(!material::is_bar(wood), "{wood}");
            assert_eq!(material::kind(wood), material::Kind::Goods, "{wood}");
            for &(name, m) in &named {
                assert!(material::block_of(m) != wood, "a block of {name}");
                assert!(material::bar_of(m) != wood, "a bar of {name}");
            }
        }
    }

    #[test]
    fn coins_keep_their_metal_under_every_stamp() {
        let plain = material::COPPER_COINS..=material::SYLUVEL_COINS;
        for (coins, metal) in plain.zip(material::COIN_METALS) {
            for stamp in [0, 1, 7, 900] {
                let struck = material::stamped(coins, stamp);
                assert!(material::is_coins(struck));
                assert_eq!(material::class(struck), coins);
                assert_eq!(material::coin_metal(struck), Some(metal));
                assert_eq!(material::coin_stamp(struck), stamp);
                assert_eq!(material::kind(struck), material::Kind::Goods);
                assert!(material::matches(coins, struck));
                assert!(stamp == 0 || !material::matches(struck, coins));
            }
        }
        for other in 0..material::COPPER_COINS {
            assert!(!material::is_coins(other) && material::coin_metal(other).is_none());
        }
    }

    #[test]
    fn demon_ash_is_set_like_a_cut_gem_and_is_nothing_else() {
        use material::*;
        for n in 0..ASHES {
            let m = ash_of(n);
            assert_eq!(ash_kind(m), Some(n));
            assert_eq!((class(m), kind(m)), (DEMON_ASH, Kind::Goods));
            assert!(matches(CUT_GEM, m) && matches(DEMON_ASH, m));
            assert!(!matches(GEM, m) && !matches(m, DEMON_ASH) && !matches(DEMON_ASH, CUT_GEM));
            assert!(cut_gem(m).is_none() && wood_kind(m).is_none() && !is_bar(m));
            assert!(block_stone(m).is_none() && !is_coins(m) && !is_base_food(m));
            assert!(m < 200, "{m}");
        }
        for other in (0..=DEMON_ASH).chain([ash_of(ASHES - 1) + 1]) {
            assert_eq!(ash_kind(other), None, "{other}");
        }
    }

    #[test]
    fn a_cut_gem_keeps_its_gem_and_its_cut() {
        use material::*;
        let mut seen = vec![CUT_GEM, GEM];
        for gem in GEMS {
            assert_eq!(kind(gem), Kind::Gem);
            assert!(matches(GEM, gem) && !matches(CUT_GEM, gem));
            for cut in 0..CUTS {
                let m = cut_of(gem, cut);
                assert!(!seen.contains(&m), "{m} twice");
                seen.push(m);
                assert_eq!(cut_gem(m), Some((gem, cut)));
                assert_eq!((class(m), kind(m)), (CUT_GEM, Kind::Goods));
                assert!(matches(CUT_GEM, m) && !matches(GEM, m) && !matches(m, CUT_GEM));
                assert!(!is_coins(m) && !is_bar(m) && block_stone(m).is_none());
                assert!(wood_kind(m).is_none() && dug(m).is_none());
            }
        }
        for m in (0..COPPER_COINS).filter(|m| !seen[2..].contains(m)) {
            assert_eq!(cut_gem(m), None, "{m}");
            assert!(seen.iter().all(|&s| block_of(m) != s), "{m}");
        }
        assert_eq!(cut_of(GOLD, 1), CUT_GEM);
    }

    #[test]
    fn base_foods_fall_in_seven_groups() {
        let groups: Vec<u8> = material::BASE_FOODS
            .iter()
            .map(|&m| material::food_group(m))
            .collect();
        assert!(groups.iter().all(|&g| g > 0));
        let mut seen = groups.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), material::FOOD_GROUPS);
        assert_eq!(
            material::food_group(material::APPLES),
            material::food_group(material::PEARS)
        );
        assert_eq!(
            material::food_group(material::BERRIES),
            material::food_group(material::PEARS)
        );
        assert_eq!(
            material::food_group(material::DIMCAP),
            material::food_group(material::MIRECAP)
        );
        assert_ne!(
            material::food_group(material::SUNROOT),
            material::food_group(material::GOLDGRAIN)
        );
        assert_eq!(material::food_group(material::MEAL), 0);
        assert_eq!(material::food_group(material::CURED), 0);
    }

    #[test]
    fn packing_round_trips() {
        assert_eq!(Tile::new(1, Shape::Ramp).shape(), Shape::Ramp);
        let t = Tile::new(4095, Shape::Stair)
            .with_designated(true)
            .with_revealed(true);
        assert_eq!(t.material(), 4095);
        assert_eq!(t.shape(), Shape::Stair);
        assert!(t.designated() && t.revealed());
        let t = t.with_shape(Shape::Wall).with_designated(false);
        assert_eq!(t.material(), 4095);
        assert_eq!(t.shape(), Shape::Wall);
        assert!(!t.designated() && t.revealed());
        assert!(!t.with_revealed(false).revealed());
    }

    #[test]
    fn digging_keeps_the_stone_ore_and_rare_find_it_was() {
        use material::*;
        assert_eq!(dug(GRANITE), Some(GRANITE));
        assert_eq!(dug(STONE), Some(STONE));
        assert_eq!(dug(IRON_ORE), Some(IRON_ORE));
        assert_eq!(dug(ORE), Some(ORE));
        for m in [MARBLE, GOLD, SYLUVEL, RUBY, BLOCK] {
            assert_eq!(dug(m), Some(m));
        }
        for m in [SOIL, AIR, WATER, WOOD] {
            assert_eq!(dug(m), None);
        }
        assert!(is_vein(SYLUVEL) && is_vein(DIAMOND) && is_vein(COPPER_ORE));
        assert_eq!((left(GOLD), left(IRON_ORE)), (STONE, STONE));
        assert_eq!((left(MARBLE), left(GRANITE)), (MARBLE, GRANITE));
        assert!(!is_vein(MARBLE) && is_rock(MARBLE) && !is_rock(SOIL) && !is_rock(BLOCK));
        assert_eq!(Tile::new(WATER, Shape::Liquid).shape(), Shape::Liquid);
        assert!(!Tile::new(WATER, Shape::Liquid).walkable());
        assert!(!Tile::new(WATER, Shape::Liquid).see_through_down());
    }

    #[test]
    fn only_floor_and_stair_are_walkable() {
        assert!(Tile::new(material::STONE, Shape::Floor).walkable());
        assert!(Tile::new(material::STONE, Shape::Stair).walkable());
        assert!(Tile::new(material::STONE, Shape::Ramp).walkable());
        assert!(!Tile::new(material::STONE, Shape::Wall).walkable());
        assert!(!Tile::new(material::AIR, Shape::Open).walkable());
    }

    #[test]
    fn cavern_floors_know_their_layer_and_kind() {
        assert_eq!(material::cavern_layer(material::CAVERN_UPPER), Some(0));
        assert_eq!(material::cavern_layer(material::CAVERN_MIDDLE), Some(1));
        assert_eq!(material::cavern_layer(material::CAVERN_LOWER), Some(2));
        assert_eq!(material::cavern_layer(material::SOIL), None);
        assert_eq!(material::cavern_layer(material::STONE), None);
        assert_eq!(material::kind(material::AIR), material::Kind::Air);
        assert_eq!(material::kind(material::CAVERN_LOWER), material::Kind::Soil);
        assert_eq!(material::kind(material::MEAT), material::Kind::Goods);
    }
    #[test]
    fn blocks_and_bars_keep_what_they_were_made_from() {
        use material::*;
        assert_eq!(block_of(STONE), BLOCK);
        assert_eq!(block_stone(BLOCK), Some(STONE));
        let granite = block_of(GRANITE);
        assert_ne!(granite, BLOCK);
        assert_eq!(block_stone(granite), Some(GRANITE));
        assert_eq!(block_stone(block_of(MARBLE)), Some(MARBLE));
        assert_eq!(block_of(WOOD), BLOCK);
        assert_eq!(block_stone(GRANITE), None);
        assert_eq!(bar_of(COPPER_ORE), COPPER_BAR);
        assert_eq!(bar_of(IRON_ORE), IRON_BAR);
        assert_eq!(bar_of(ORE), METAL);
        for m in [COPPER_BAR, TIN_BAR, IRON_BAR, BRONZE_BAR, STEEL_BAR, METAL] {
            assert_eq!(class(m), METAL);
            assert!(is_bar(m));
        }
        assert_eq!(class(granite), BLOCK);
        assert_eq!(class(GRANITE), STONE);
        assert_eq!(class(MARBLE), STONE);
        assert_eq!(class(COPPER_ORE), ORE);
        assert_eq!(class(WOOD), WOOD);
        assert!(matches(STONE, GRANITE) && matches(BLOCK, granite) && matches(METAL, TIN_BAR));
        assert!(matches(GRANITE, GRANITE) && !matches(GRANITE, SLATE));
        assert!(!matches(STONE, granite) && !matches(WOOD, STONE));
        assert!(sturdiness(granite) >= sturdiness(BLOCK));
        assert!(granite < 4096, "fits a tile");
    }

    #[test]
    fn sturdiness_climbs_from_soil_to_syluvel() {
        use material::*;
        let order = [SOIL, WOOD, STONE, BLOCK, GRANITE, METAL, SYLUVEL];
        for pair in order.windows(2) {
            assert!(sturdiness(pair[0]) < sturdiness(pair[1]), "{pair:?}");
            assert!(hit_points(pair[0]) < hit_points(pair[1]));
        }
        assert_eq!(hit_points(SOIL), HIT_POINTS_PER_STURDINESS);
        assert!(sturdiness(QUARTZITE) > sturdiness(STONE));
        assert!(sturdiness(BASALT) > sturdiness(STONE));
    }

    #[test]
    fn finish_is_low_for_soil_and_stone_and_high_for_fine_things() {
        use material::*;
        assert!(finish(SOIL) <= finish(STONE) && finish(STONE) < finish(BLOCK));
        assert!(finish(BLOCK) < finish(MARBLE) && finish(MARBLE) < finish(METAL));
        assert!(finish(METAL) < finish(DIAMOND) && finish(DIAMOND) < finish(SYLUVEL));
        assert!(finish(STONE) >= 1);
    }

    #[test]
    fn meals_rank_from_basic_to_extravagant() {
        use material::*;
        let tiers: Vec<_> = MEALS.iter().map(|&m| meal_tier(m)).collect();
        assert_eq!(tiers, [1, 2, 3, 4]);
        for m in [SUNROOT, MEAT, CURED, FOOD, FLOUR, BASE_FOOD, 0] {
            assert_eq!(meal_tier(m), 0, "{m}");
        }
        assert_eq!((MEAL, GOOD_MEAL), (16, 83));
        assert_eq!((FINE_MEAL, EXTRAVAGANT_MEAL, BASE_FOOD), (84, 85, 86));
    }

    #[test]
    fn base_foods_are_raw_food_and_no_meal_or_store() {
        use material::*;
        for m in BASE_FOODS {
            assert!(is_base_food(m), "{m}");
            assert!(matches(BASE_FOOD, m), "{m}");
            assert!(!matches(m, BASE_FOOD), "{m}");
        }
        for m in [
            CURED,
            FOOD,
            FLOUR,
            BREW,
            DRINK,
            HAY,
            SUNROOT_SEED,
            MEAL,
            GOOD_MEAL,
        ] {
            assert!(!is_base_food(m), "{m}");
            assert!(!matches(BASE_FOOD, m), "{m}");
        }
        assert!(matches(SUNROOT, SUNROOT));
        assert!(!matches(SUNROOT, MEAT));
    }
}
