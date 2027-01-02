//! What one z-level of the map shows, and the seam to the art that turns
//! it into pixels. Pure code with no Bevy types, so it is unit-tested
//! directly.

pub(crate) mod baked;
pub(crate) mod bins;
pub(crate) mod blood;
pub(crate) mod body;
mod bone_art;
mod creature_frames;
pub(crate) mod flora;
mod frames;
pub(crate) mod icons;
pub(crate) mod iso;
mod item_art;
mod pixel;
#[cfg(test)]
mod preview;
pub(crate) mod shapes;
#[cfg(test)]
mod showcase;
pub(crate) mod snow;
mod turf;
mod wood;
#[cfg(test)]
pub(crate) mod yard;

pub use baked::Baked;
pub use creature_frames::{
    CreaturePose, animal_strip, monster_strip, raider_start, raider_strip, raider_strip_len,
};
pub use frames::{Pose, citizen_frames, citizen_strip};
use pixel::ashes::ash_name;
pub(crate) use pixel::{trunk_half, trunk_side};
/// Side of a great beast's drawing.
pub const BEAST_SIDE: usize = pixel::BIG;
use crate::land::{Corners, Land, Lands};
use crate::year::Year;
pub use pixel::{BED_GHOST, MonsterLook, dig_color, piece_color, zone_color};
pub(crate) use pixel::{FELL_MARK, FURROW, SPROUT, crop_color, mix, noise, scale};
use shapes::{Part, Thing};
use sim::{
    CHUNK, CropKind, DigKind, Furniture, ItemKind, LifeStage, Map, MaterialId, Piece, Pos,
    Priority, Sex, Shape, Species, Tile, ZoneKind, material,
};

/// A look for the map. Tiles and creatures are drawn only from what the
/// scene says is there, so a tile set or an ASCII look can stand in for
/// [`Baked`].
pub trait Art: Send + Sync {
    /// Pixels per tile edge in this art's images.
    fn px(&self) -> i32;
    /// Paints the tile at `p` into `tile`, `px` by `px` pixels, top row first.
    fn paint(&self, map: &Map, decor: Decor, p: Pos, tile: &mut [Rgb]);
    /// Where the tile at `p` shows water, paints it for that water to be
    /// drawn apart, as it moves: each pixel without it, and 255 less the
    /// share of it to add.
    fn part_water(&self, _map: &Map, _decor: Decor, _p: Pos, _out: &mut [[u8; 4]]) -> bool {
        false
    }
    /// Pixels per creature image edge.
    fn sprite_px(&self) -> usize;
    /// Draws the land as it looks at this time of the year from now on, or
    /// as soon as it can, and says how it draws it for now.
    fn year(&self, _want: Year) -> Year {
        Year::default()
    }
    /// The time of the year it draws the land at.
    fn drawn(&self) -> Year {
        Year::default()
    }
    /// RGBA pixels, `sprite_px` square, transparent around the figure.
    fn citizen(&self, look: CitizenLook) -> Vec<u8>;
    /// The frames of one pose of a citizen, each as large as a `citizen`
    /// image. An art without animation shows its one image throughout.
    fn citizen_frames(&self, look: CitizenLook, pose: Pose) -> Vec<Vec<u8>> {
        vec![self.citizen(look); pose.frames()]
    }
    fn animal(&self, species: Species, tame: bool) -> Vec<u8>;
    fn monster(&self, look: MonsterLook) -> Vec<u8>;
}

pub use sim::Folk;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outfit {
    Tunic,
    Apron,
    Coat,
    Leather,
    Mail,
    Plate,
}

impl Outfit {
    pub const ALL: [Self; 6] = [
        Self::Tunic,
        Self::Apron,
        Self::Coat,
        Self::Leather,
        Self::Mail,
        Self::Plate,
    ];
}

/// A wound as it shows on a figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hurt {
    #[default]
    None,
    Cut,
    Break,
    Burn,
    /// Treated, and bandaged.
    Dressed,
}

/// Armour put on over the clothes, by what each piece is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Kit {
    pub helm: Option<MaterialId>,
    pub mail: Option<MaterialId>,
    pub greaves: Option<MaterialId>,
    pub shield: Option<MaterialId>,
    pub jewels: Jewels,
}

/// The plain jewellery that shows on a figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Jewels {
    pub crown: Option<Jewel>,
    pub amulet: Option<Jewel>,
    pub ring: Option<Jewel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Jewel {
    pub metal: MaterialId,
    /// The cut gem set in it.
    pub gem: Option<MaterialId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CitizenLook {
    pub stage: LifeStage,
    pub folk: Folk,
    pub sex: Sex,
    pub outfit: Outfit,
    pub facing: Facing,
    pub looks: sim::Looks,
    pub kit: Kit,
    /// In winter clothes: a long thick coat with a fur collar.
    pub winter: bool,
    /// Coins or gems heaped on the crate they carry.
    pub heap: Option<MaterialId>,
    /// By [`sim::BodyPart`].
    pub hurts: [Hurt; 4],
    /// The bones they carry, drawn instead of a crate.
    pub bones: Option<MaterialId>,
    /// The statue they carry, drawn instead of a crate.
    pub statue: Option<MaterialId>,
    /// What covers them once dead.
    pub shroud: Shroud,
}

/// How somebody dead lies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shroud {
    /// Under clean linen, as the colony's own do.
    #[default]
    Linen,
    /// Under sacking, as a stranger does.
    Sacking,
    /// Nothing left but bones.
    Bones,
}

/// The side of a person that is drawn. A side view faces the right of the
/// picture and is mirrored for the left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Facing {
    #[default]
    Front,
    Back,
    Side,
}

impl Facing {
    #[cfg(test)]
    pub const ALL: [Facing; 3] = [Facing::Front, Facing::Back, Facing::Side];
}

impl CitizenLook {
    #[cfg(test)]
    pub const STAGES: [LifeStage; 4] = [
        LifeStage::Baby,
        LifeStage::Child,
        LifeStage::Adult,
        LifeStage::Elder,
    ];

    pub const SEXES: [Sex; 2] = [Sex::Female, Sex::Male];

    pub fn colony(stage: LifeStage, sex: Sex, outfit: Outfit) -> Self {
        Self {
            stage,
            sex,
            outfit,
            folk: Folk::Men,
            facing: Facing::Front,
            looks: sim::Looks::default(),
            kit: Kit::default(),
            winter: false,
            heap: None,
            hurts: [Hurt::None; 4],
            bones: None,
            statue: None,
            shroud: Shroud::default(),
        }
    }

    /// This look without what its small drawing cannot show, so that people
    /// who are drawn alike share one drawing.
    pub fn seen(mut self) -> Self {
        use sim::{FaceMark, HairStyle};
        let plain = sim::Looks::default();
        let helmed = self.kit.helm.is_some() || self.outfit == Outfit::Plate;
        let grown = self.stage >= LifeStage::Adult;
        if grown {
            self.stage = LifeStage::Adult;
        }
        let l = &mut self.looks;
        (l.eyes, l.nose, l.dress) = (plain.eyes, plain.nose, plain.dress);
        if l.grey >= 2 {
            l.hair = plain.hair;
        }
        let shows = |mark| {
            let drawn = matches!(mark, FaceMark::HeavyBrows | FaceMark::Birthmark);
            (drawn && l.marks.contains(&Some(mark))).then_some(mark)
        };
        l.marks = [shows(FaceMark::HeavyBrows), shows(FaceMark::Birthmark)];
        if helmed && grown {
            l.style = match l.style {
                HairStyle::Topknot | HairStyle::Crest | HairStyle::Tuft => HairStyle::Bald,
                HairStyle::Bun | HairStyle::Tousled => HairStyle::Short,
                style => style,
            };
        }
        if helmed {
            self.kit.jewels.crown = None;
        }
        if self.stage == LifeStage::Baby {
            self.looks = sim::Looks {
                hair: l.hair,
                grey: l.grey,
                skin: l.skin,
                cloth: l.cloth,
                ..plain
            };
            (self.kit, self.hurts) = (Kit::default(), [Hurt::None; 4]);
            self.winter = false;
        }
        self
    }

    #[cfg(test)]
    pub fn colony_variants() -> impl Iterator<Item = Self> {
        Folk::ALL.into_iter().flat_map(|folk| {
            Self::STAGES.into_iter().flat_map(move |stage| {
                Self::SEXES.into_iter().flat_map(move |sex| {
                    [Outfit::Tunic, Outfit::Apron, Outfit::Coat]
                        .into_iter()
                        .map(move |outfit| Self {
                            folk,
                            ..Self::colony(stage, sex, outfit)
                        })
                })
            })
        })
    }
}

/// Adult sprites as a transparent grid. Rows follow folk and sex, and
/// columns follow outfit order. Each cell is one sprite at native size.
pub fn citizen_sheet(art: &impl Art) -> (usize, usize, Vec<u8>) {
    let side = art.sprite_px();
    let width = Outfit::ALL.len() * side;
    let height = Folk::ALL.len() * CitizenLook::SEXES.len() * side;
    let mut sheet = vec![0; width * height * 4];

    for (row, (folk, sex)) in Folk::ALL
        .into_iter()
        .flat_map(|folk| CitizenLook::SEXES.map(|sex| (folk, sex)))
        .enumerate()
    {
        for (col, outfit) in Outfit::ALL.into_iter().enumerate() {
            let image = art.citizen(CitizenLook {
                folk,
                ..CitizenLook::colony(LifeStage::Adult, sex, outfit)
            });
            for (y, pixels) in image.chunks_exact(side * 4).enumerate() {
                let start = ((row * side + y) * width + col * side) * 4;
                sheet[start..start + pixels.len()].copy_from_slice(pixels);
            }
        }
    }
    (width, height, sheet)
}

/// World units per tile edge. The camera, sprites and picking use these,
/// whatever an art's pixel size.
pub const TILE: i32 = 32;

pub type Rgb = [u8; 3];

/// A designation as drawn: what, how urgent, and whether it is only planned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mark {
    pub kind: DigKind,
    pub priority: Priority,
    pub blueprint: bool,
    pub unreachable: bool,
}

/// Goods lying on a tile as drawn: the material and how full the tile
/// looks, 1 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Goods {
    pub material: MaterialId,
    pub fill: u8,
}

impl Goods {
    /// `None` for an empty pile.
    pub fn new(material: MaterialId, amount: u16) -> Option<Goods> {
        (amount > 0).then(|| Goods {
            // Every stamp looks the same.
            material: if material::is_coins(material) {
                material::class(material)
            } else {
                material
            },
            fill: amount.div_ceil(10).min(4) as u8,
        })
    }
}

/// Everything drawn over a tile besides the tile itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Decor {
    pub mark: Option<Mark>,
    pub stockpile: bool,
    /// Inside a burrow citizens are held to.
    pub burrow: bool,
    /// In the Gather zone.
    pub gather: bool,
    /// Poured water on the tile, 1 to 7, 0 for none.
    pub water: u8,
    /// Magma on the tile, 1 to 7, 0 for none.
    pub magma: u8,
    pub fire: bool,
    /// A minecart stands here.
    pub cart: bool,
    pub goods: Option<Goods>,
    pub piece: Option<Furniture>,
    /// Which tile of a piece of furniture stands here, and of one planned.
    pub part: Option<Part>,
    pub plan: Option<Part>,
    /// What the furniture or door here is made of.
    pub made: MaterialId,
    /// A piece still to be built.
    pub site: Option<Piece>,
    pub zone: Option<ZoneKind>,
    pub plant: Option<PlantLook>,
    pub tree: Option<TreeLook>,
    pub plot: Option<PlotLook>,
    pub item: Option<ItemLook>,
    pub mech: Option<MechLook>,
    /// Blood on the ground.
    pub blood: Option<sim::BloodLook>,
    /// What the level above has over this tile, drawn faint.
    pub ghost: Option<Ghost>,
    /// A plan or job on a level above (`up`) or below (`down`) this tile.
    pub up: bool,
    pub down: bool,
    /// What the ground is like where its soil lies under the sky, here or
    /// down through open air.
    pub turf: Corners,
    /// The [cover](Year::cover) where some snow was taken, here or down
    /// through open air.
    pub snow: Option<u8>,
}

/// What the level above shows through as a faint outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ghost {
    Wall,
    Floor,
    Plan,
    /// A part of a tree on the level above.
    /// A part of a tree on the level above, and whether it is a cavern mushroom.
    Tree(sim::TreePart, bool),
}

/// A placed lever, bridge, trap or piston wall. `on` is thrown for a lever,
/// raised for a bridge, ready for a trap and extended for a piston, whose
/// `facing` (0 east, 1 west, 2 south, 3 north) is drawn as an arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MechLook {
    pub kind: sim::MechKind,
    pub on: bool,
    pub facing: u8,
}

/// The top item lying on a tile, up to two more below it (drawn as a small
/// stack), and whether still more lie under those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemLook {
    pub kind: ItemKind,
    pub material: MaterialId,
    pub quality: sim::Quality,
    pub below: [Option<(ItemKind, MaterialId)>; 2],
    pub more: bool,
    /// The cut gem set in the top one.
    pub gem: Option<MaterialId>,
}

/// The material a wet book is drawn of: no book is made of water.
pub const WET_BOOK: MaterialId = sim::material::WATER;

/// The material an item is drawn in. A book has none of its own: a codex is
/// bound in leather, a scroll is parchment and a slab is stone.
pub fn looks_made_of(world: &sim::World, item: &sim::Item) -> MaterialId {
    use sim::{Medium, material};
    let Some(id) = item.book else {
        return item.material;
    };
    if world.book_wet(id) {
        return WET_BOOK;
    }
    match world.people().lore.books.get(id as usize).map(|b| b.medium) {
        Some(Medium::Scroll) => material::PARCHMENT,
        Some(Medium::Slab) => material::STONE,
        _ => material::LEATHER,
    }
}

/// How far a farm plot has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlotStage {
    /// Ordered, and not yet tilled.
    Planned,
    /// Nothing is sown.
    Tilled,
    Sown,
    Sprout,
    Half,
    Ripe,
}

impl PlotStage {
    pub fn of(crop: Option<sim::Crop>) -> PlotStage {
        let Some(crop) = crop else {
            return PlotStage::Tilled;
        };
        // In hundredths of the way.
        match crop.growth * 100 / crop.kind.ripe_at() {
            _ if crop.ripe() => PlotStage::Ripe,
            0..10 => PlotStage::Sown,
            10..45 => PlotStage::Sprout,
            _ => PlotStage::Half,
        }
    }
}

/// A farm plot and what grows on it. The fort tells only ripe crops from
/// the rest; first person shows every stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlotLook {
    pub crop: Option<CropKind>,
    pub stage: PlotStage,
    /// Fertilized, drawn with darker furrows.
    pub fed: bool,
    /// Not a plot: a floor ordered to be spread with soil.
    pub soil: bool,
}

/// A wild plant: what kind, whether grown, whether its fruit is ripe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlantLook {
    pub kind: sim::PlantKind,
    pub grown: bool,
    pub ripe: bool,
    /// A fruit tree marked for felling.
    pub marked: bool,
    /// Which of its looks it has, see [`tree_form`].
    pub form: u8,
    pub land: Land,
    /// In a wetland, beside open water.
    pub wet: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TreeLook {
    pub part: sim::TreePart,
    /// The kind of wood it is, plain where nothing says.
    pub wood: MaterialId,
    pub marked: bool,
    /// A giant mushroom of a cavern, not a tree of the surface.
    pub cave: bool,
    /// Which of its kind's looks the tree has, see [`tree_form`].
    pub form: u8,
}

/// Looks each kind of tree has.
pub const TREE_FORMS: u8 = 8;

/// Mixed into a column to pick its tree's look.
const FORM_SALT: u64 = 0x1d8e_4e27_c47d_124f;

/// The look of the tree on the column of `p`: the same on every level and
/// for as long as it stands, and never that of a tree on a tile beside it,
/// cornerwise too, since the parity of the column is half of it.
pub fn tree_form(p: Pos) -> u8 {
    let column = u64::from(p.x as u32) << 32 | u64::from(p.y as u32);
    let draw = sim::Rng::mixed(FORM_SALT ^ column).range_i32(0, 2);
    (p.x & 1 | (p.y & 1) << 1 | draw << 2) as u8
}

impl TreeLook {
    /// The look of the tree part on `p`.
    pub fn of(world: &sim::World, p: Pos, part: sim::TreePart, marked: bool) -> TreeLook {
        let wood = world
            .tree_base_at(p)
            .map_or(material::WOOD, |base| world.tree_wood(base));
        TreeLook {
            part,
            marked,
            cave: world.cavern_of(p).is_some(),
            wood,
            form: tree_form(p),
        }
    }

    /// Whether its leaves turn and fall: not needles, nor a mushroom's cap.
    pub fn sheds(&self) -> bool {
        !self.cave && self.wood != material::PINE
    }

    /// Whether moss grows on it, at the foot.
    pub fn mossy(&self) -> bool {
        !self.cave && self.part == sim::TreePart::Base && pixel::form(self.form).shape == 1
    }

    /// A grown tree's crown casts a shadow; a sapling, trunk or branch
    /// does not.
    pub fn shades(&self) -> bool {
        matches!(self.part, sim::TreePart::Whole | sim::TreePart::Crown)
    }
}

/// The words in front of an item made of `m`: "tin" for a tin bar.
pub fn made_of(m: MaterialId) -> &'static str {
    if material::is_bar(m) || material::WOOD_KINDS.contains(&m) {
        sim::gear_word(m)
    } else {
        material_name(m)
    }
}

/// Goods by name, with the stamp on coins: "silver coins (Kelmor, 252)".
pub fn goods_name(world: &sim::World, m: MaterialId) -> String {
    let name = material_name(m);
    match world.coin_stamp(m) {
        Some(stamp) => format!("{name} ({stamp})"),
        None => name.to_owned(),
    }
}

pub fn material_name(m: MaterialId) -> &'static str {
    match material::class(m) {
        material::COPPER_COINS => return "copper coins",
        material::SILVER_COINS => return "silver coins",
        material::GOLD_COINS => return "gold coins",
        material::SYLUVEL_COINS => return "syluvel coins",
        _ => {}
    }
    match m {
        material::AIR => "air",
        material::SOIL => "soil",
        material::MUD => "mud",
        material::ICE => "ice",
        material::CAVERN_UPPER | material::CAVERN_MIDDLE | material::CAVERN_LOWER => "cavern soil",
        material::HAY => "hay",
        material::MILK => "milk",
        material::WOOL => "wool",
        material::EGGS => "eggs",
        material::HIDE => "hide",
        material::CLOTH => "cloth",
        material::LEATHER => "leather",
        material::PAPER => "paper",
        material::FLOUR => "flour",
        material::MEDICINE => "medicine",
        material::PLANKS => "planks",
        material::PARCHMENT => "parchment",
        material::INK => "ink",
        material::BINDING => "binding",
        material::STONE => "stone",
        material::ORE => "ore",
        material::FOOD => "food",
        material::DRINK => "drink",
        material::BLOCK => "block",
        material::METAL => "metal",
        material::WOOD => "wood",
        material::OAK => "oak wood",
        material::BIRCH => "birch wood",
        material::PINE => "pine wood",
        material::WILLOW => "willow wood",
        material::FUNGUS_WOOD => "fungus wood",
        material::APPLEWOOD => "applewood",
        material::PEARWOOD => "pearwood",
        m if material::wood_kind(m).is_some() => plank_name(m),
        material::CARCASS => "carcass",
        material::MEAT => "meat",
        material::BERRIES => "berries",
        material::APPLES => "apples",
        material::PEARS => "pears",
        material::CURED => "cured meat",
        material::SUNROOT => "sunroot",
        material::DIMCAP => "dimcap",
        material::SUNROOT_SEED => "sunroot seed",
        material::DIMCAP_SEED => "dimcap spore",
        material::GOLDGRAIN => "goldgrain",
        material::FLAX => "flax",
        material::HOPVINE => "hopvine",
        material::MIRECAP => "mirecap",
        material::PALEMALT => "palemalt",
        material::SILKCAP => "silkcap",
        material::GOLDGRAIN_SEED => "goldgrain seed",
        material::FLAX_SEED => "flax seed",
        material::HOPVINE_SEED => "hopvine seed",
        material::MIRECAP_SEED => "mirecap spore",
        material::PALEMALT_SEED => "palemalt spore",
        material::SILKCAP_SEED => "silkcap spore",
        material::MEAL => "meal",
        material::GOOD_MEAL => "good meal",
        material::FINE_MEAL => "fine meal",
        material::EXTRAVAGANT_MEAL => "extravagant meal",
        material::BASE_FOOD => "any food",
        material::BREW => "brew",
        material::WATER => "water",
        material::SANDSTONE => "sandstone",
        material::LIMESTONE => "limestone",
        material::SHALE => "shale",
        material::SLATE => "slate",
        material::QUARTZITE => "quartzite",
        material::GRANITE => "granite",
        material::BASALT => "basalt",
        material::ALABASTER => "alabaster",
        material::MARBLE => "marble",
        material::OBSIDIAN => "obsidian",
        material::DEEP_ROCK => "deep rock",
        material::COPPER_ORE => "copper ore",
        material::TIN_ORE => "tin ore",
        material::IRON_ORE => "iron ore",
        material::SILVER => "silver",
        material::GOLD => "gold",
        material::SYLUVEL => "syluvel thread",
        material::AMETHYST => "amethyst",
        material::GARNET => "garnet",
        material::SAPPHIRE => "sapphire",
        material::RUBY => "ruby",
        material::DIAMOND => "diamond",
        material::COPPER_BAR => "copper bar",
        material::TIN_BAR => "tin bar",
        material::IRON_BAR => "iron bar",
        material::BRONZE_BAR => "bronze bar",
        material::STEEL_BAR => "steel bar",
        material::CHARCOAL => "charcoal",
        material::BONE => "bone",
        material::BONE_CARVING => "bone carving",
        material::BEAST_BONE => "beast bone",
        material::WYRM_BONE => "wyrm bone",
        material::GIANT_BONE => "giant bone",
        material::ROC_BONE => "roc bone",
        material::HYDRA_BONE => "hydra bone",
        material::TITAN_BONE => "titan bone",
        material::BEAST_CARVING => "beast bone carving",
        material::GEM => "rough gem",
        material::CUT_GEM => "cut gem",
        material::DEMON_ASH => "demon ash",
        m if material::cut_gem(m).is_some() => cut_gem_name(m),
        _ => ash_name(m).unwrap_or_else(|| block_name(m)),
    }
}

fn cut_gem_name(m: MaterialId) -> &'static str {
    let Some((gem, cut)) = material::cut_gem(m) else {
        return "cut gem";
    };
    let names = match gem {
        material::AMETHYST => ["cut amethyst", "fine cut amethyst", "flawless amethyst"],
        material::GARNET => ["cut garnet", "fine cut garnet", "flawless garnet"],
        material::SAPPHIRE => ["cut sapphire", "fine cut sapphire", "flawless sapphire"],
        material::RUBY => ["cut ruby", "fine cut ruby", "flawless ruby"],
        _ => ["cut diamond", "fine cut diamond", "flawless diamond"],
    };
    names[usize::from(cut)]
}

fn plank_name(m: MaterialId) -> &'static str {
    match material::wood_kind(m) {
        Some(material::OAK) => "oak planks",
        Some(material::BIRCH) => "birch planks",
        Some(material::PINE) => "pine planks",
        Some(material::WILLOW) => "willow planks",
        Some(material::FUNGUS_WOOD) => "fungus wood planks",
        Some(material::APPLEWOOD) => "applewood planks",
        Some(material::PEARWOOD) => "pearwood planks",
        _ => "unknown",
    }
}

/// A block cut from a stone is named for it.
fn block_name(m: MaterialId) -> &'static str {
    match material::block_stone(m) {
        Some(material::SANDSTONE) => "sandstone block",
        Some(material::LIMESTONE) => "limestone block",
        Some(material::SHALE) => "shale block",
        Some(material::SLATE) => "slate block",
        Some(material::QUARTZITE) => "quartzite block",
        Some(material::GRANITE) => "granite block",
        Some(material::BASALT) => "basalt block",
        Some(material::ALABASTER) => "alabaster block",
        Some(material::MARBLE) => "marble block",
        Some(material::OBSIDIAN) => "obsidian block",
        _ => "unknown",
    }
}

/// What a tile's look depends on besides itself: open sky above it, and
/// which sides (north, east, south, west) border a wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Around {
    pub sky: bool,
    pub walls: [bool; 4],
}

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

impl Around {
    pub fn of(map: &Map, p: Pos) -> Around {
        let top = map.size().2;
        let sky = (p.z + 1..top).all(|z| {
            map.get(Pos::new(p.x, p.y, z))
                .is_some_and(|t| t.shape() == Shape::Open)
        });
        let walls = SIDES.map(|(dx, dy)| {
            map.get(p.offset(dx, dy, 0))
                .is_some_and(|t| t.shape() == Shape::Wall)
        });
        Around { sky, walls }
    }

    pub fn bits(self) -> u32 {
        self.walls
            .iter()
            .enumerate()
            .fold(u32::from(self.sky), |b, (i, &w)| {
                b | u32::from(w) << (i + 1)
            })
    }
}

/// Shore edges clockwise from north, followed by the four corners
/// clockwise from northeast. Nearby water at a different height still
/// reads as open water when a river or coast crosses a slope.
pub(crate) fn shore_banks(map: &Map, p: Pos) -> u8 {
    SIDES
        .into_iter()
        .chain([(1, -1), (1, 1), (-1, 1), (-1, -1)])
        .enumerate()
        .fold(0, |mask, (i, (dx, dy))| {
            let neighbor = p.offset(dx, dy, 0);
            let bank = [neighbor.up(), neighbor, neighbor.down()]
                .into_iter()
                .filter_map(|at| map.get(at))
                .find(|tile| tile.shape() != Shape::Open)
                .is_some_and(|tile| tile.revealed() && tile.shape() != Shape::Liquid);
            mask | (u8::from(bank) << i)
        })
}

/// Designations on level `z`, indexed by `y * width + x`.
pub fn designations(map: &Map, jobs: impl Iterator<Item = (Pos, Mark)>, z: i32) -> Vec<Decor> {
    let (sx, sy, _) = map.size();
    let mut out = vec![Decor::default(); (sx * sy) as usize];
    for (p, mark) in jobs {
        if p.z == z {
            out[(p.y * sx + p.x) as usize].mark = Some(mark);
        }
    }
    out
}

/// Adds furniture, sites and zone tiles on level `z` to `decor`.
pub fn lay_rooms(
    map: &Map,
    decor: &mut [Decor],
    pieces: impl Iterator<Item = (Pos, Furniture)>,
    sites: impl Iterator<Item = (Pos, Piece)>,
    zones: impl Iterator<Item = (sim::Area, ZoneKind)>,
    z: i32,
) {
    let size = map.size();
    let sx = size.0;
    for (area, kind) in zones {
        let Some(level) = sim::Area::new(
            sim::Pos::new(area.min().x, area.min().y, z),
            sim::Pos::new(area.max().x, area.max().y, z),
        )
        .clamped(size)
        .filter(|_| (area.min().z..=area.max().z).contains(&z)) else {
            continue;
        };
        for p in level.positions() {
            decor[(p.y * sx + p.x) as usize].zone = Some(kind);
        }
    }
    let mut chairs = Vec::new();
    for (p, piece) in pieces.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].piece = Some(piece);
        match piece {
            Furniture::Annex => {}
            Furniture::Chair => chairs.push(p),
            _ => lay_parts(map, decor, Part::of(piece, p), false),
        }
    }
    // A chair faces the table beside it.
    for p in chairs {
        let table = |&(dx, dy, _): &(i32, i32, u8)| {
            let q = p.offset(dx, dy, 0);
            map.get(q).is_some() && decor[(q.y * sx + q.x) as usize].piece == Some(Furniture::Table)
        };
        let sides = [(0, 1, 0), (0, -1, 1), (-1, 0, 2), (1, 0, 3)];
        let facing = sides.iter().find(|s| table(s)).map_or(0, |s| s.2);
        let parts = Part::of(Furniture::Chair, p).map(|(q, part)| (q, Part { facing, ..part }));
        lay_parts(map, decor, parts, false);
    }
    for (p, piece) in sites.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].site = Some(piece);
        if let Piece::Furniture(f) = piece
            && f != Furniture::Annex
        {
            lay_parts(map, decor, Part::of(f, p), true);
        }
    }
}

/// Lays each part of a piece on its own tile, which is how a tile beside a
/// workshop's own knows what stands on it.
fn lay_parts(
    map: &Map,
    decor: &mut [Decor],
    parts: impl Iterator<Item = (Pos, Part)>,
    planned: bool,
) {
    let sx = map.size().0;
    for (p, part) in parts.filter(|&(p, _)| map.get(p).is_some()) {
        let d = &mut decor[(p.y * sx + p.x) as usize];
        *(if planned { &mut d.plan } else { &mut d.part }) = Some(part);
    }
}

/// Turns the engines on level `z`, laid by [`lay_rooms`], the way they aim.
pub fn lay_facings(
    map: &Map,
    decor: &mut [Decor],
    engines: impl Iterator<Item = (Pos, Furniture, u8)>,
    z: i32,
) {
    for (p, piece, facing) in engines.filter(|(p, ..)| p.z == z) {
        let parts = Part::of(piece, p).map(|(q, part)| (q, Part { facing, ..part }));
        lay_parts(map, decor, parts, false);
    }
}

/// Takes the glow out of the magma benches on level `z`, laid by
/// [`lay_rooms`], that have no magma in reach.
pub fn lay_cold(
    map: &Map,
    decor: &mut [Decor],
    shops: impl Iterator<Item = (Pos, sim::WorkshopKind)>,
    z: i32,
) {
    for (p, kind) in shops.filter(|(p, _)| p.z == z) {
        let whole = Thing::Cold(kind);
        let parts = Part::of(Furniture::Workshop(kind), p);
        let parts = parts.map(|(q, part)| (q, Part { whole, ..part }));
        lay_parts(map, decor, parts, false);
    }
}

/// Shows who lies where on level `z`: a shut coffin, or a mound and a stone.
pub fn lay_graves(map: &Map, decor: &mut [Decor], graves: impl Iterator<Item = Pos>, z: i32) {
    let sx = map.size().0;
    for p in graves.filter(|p| p.z == z) {
        let d = &mut decor[(p.y * sx + p.x) as usize];
        d.part = Some(Part::grave(d.piece == Some(Furniture::Coffin)));
    }
}

/// Shows the burial pits on level `z`, each tile with how many lie in it.
pub fn lay_pits(map: &Map, decor: &mut [Decor], pits: impl Iterator<Item = (Pos, usize)>, z: i32) {
    let sx = map.size().0;
    for (p, held) in pits.filter(|(p, _)| p.z == z) {
        let d = &mut decor[(p.y * sx + p.x) as usize];
        if d.part.is_none() && d.piece.is_none() {
            d.part = Some(Part::pit(held));
        }
    }
}

/// Shows what each statue on level `z`, laid by [`lay_rooms`], is of.
pub fn lay_statues(
    map: &Map,
    decor: &mut [Decor],
    statues: impl Iterator<Item = (Pos, sim::Likeness)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, shows) in statues.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].part = Some(Part::statue(shows));
    }
}

/// Adds the ghost of level `z + 1` to `decor`: built walls and floors
/// (stairs and ramps count as floor), and `plans` there that nothing is
/// built on yet.
pub fn lay_above(map: &Map, decor: &mut [Decor], plans: impl Iterator<Item = Pos>, z: i32) {
    let (sx, sy, _) = map.size();
    for y in 0..sy {
        for x in 0..sx {
            let ghost = map.get(Pos::new(x, y, z + 1)).and_then(|t| {
                if !matches!(t.material(), material::BLOCK | material::WOOD)
                    && material::wood_kind(t.material()).is_none()
                {
                    return None;
                }
                match t.shape() {
                    Shape::Wall => Some(Ghost::Wall),
                    Shape::Floor | Shape::Stair | Shape::Ramp => Some(Ghost::Floor),
                    _ => None,
                }
            });
            decor[(y * sx + x) as usize].ghost = ghost;
        }
    }
    for p in plans.filter(|p| p.z == z + 1) {
        decor[(p.y * sx + p.x) as usize]
            .ghost
            .get_or_insert(Ghost::Plan);
    }
}

/// Adds the tree parts of level `z + 1` to `decor` as ghosts where no
/// wall, floor or plan is already shown.
pub fn lay_trees_above(
    map: &Map,
    decor: &mut [Decor],
    parts: impl Iterator<Item = (Pos, sim::TreePart, bool)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, part, cave) in parts.filter(|(p, ..)| p.z == z + 1) {
        decor[(p.y * sx + p.x) as usize]
            .ghost
            .get_or_insert(Ghost::Tree(part, cave));
    }
}

/// Marks the tiles of level `z` that have a plan or job on another level.
pub fn lay_elsewhere(map: &Map, decor: &mut [Decor], plans: impl Iterator<Item = Pos>, z: i32) {
    let sx = map.size().0;
    for p in plans.filter(|p| p.z != z) {
        let d = &mut decor[(p.y * sx + p.x) as usize];
        d.up |= p.z > z;
        d.down |= p.z < z;
    }
}

/// Adds farm plots on level `z` to `decor`.
pub fn lay_plots(
    map: &Map,
    decor: &mut [Decor],
    plots: impl Iterator<Item = (Pos, PlotLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in plots.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].plot = Some(look);
    }
}

/// Adds wild plants on level `z` to `decor`.
pub fn lay_plants(
    map: &Map,
    decor: &mut [Decor],
    plants: impl Iterator<Item = (Pos, PlantLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in plants.filter(|(p, _)| p.z == z && map.get(*p).is_some_and(|t| t.revealed())) {
        decor[(p.y * sx + p.x) as usize].plant = Some(look);
    }
}

/// Adds trees on level `z` to `decor`.
pub fn lay_trees(
    map: &Map,
    decor: &mut [Decor],
    trees: impl Iterator<Item = (Pos, TreeLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in trees.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].tree = Some(look);
    }
}

/// Adds items on level `z` to `decor`.
pub fn lay_items(
    map: &Map,
    decor: &mut [Decor],
    items: impl Iterator<Item = (Pos, ItemLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in items.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].item = Some(look);
    }
}

/// Adds levers, bridges and traps on level `z` to `decor`.
pub fn lay_mechs(
    map: &Map,
    decor: &mut [Decor],
    mechs: impl Iterator<Item = (Pos, MechLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in mechs.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].mech = Some(look);
    }
}

/// Says what the furniture and doors on level `z` are made of.
pub fn lay_made(
    map: &Map,
    decor: &mut [Decor],
    made: impl Iterator<Item = (Pos, MaterialId)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, material) in made.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].made = material;
    }
}

/// Puts the boxes and barrels of the stores on level `z` in `decor`, each
/// with what lies on its tile inside it.
pub fn lay_bins(
    map: &Map,
    decor: &mut [Decor],
    stood: impl Iterator<Item = (Pos, bins::BinLook, MaterialId)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look, made) in stood.filter(|(p, ..)| p.z == z) {
        let d = &mut decor[(p.y * sx + p.x) as usize];
        (d.part, d.made) = (Some(look.part()), made);
        (d.goods, d.item) = (None, None);
    }
}

/// Says which furniture on level `z` has a gem set in it.
pub fn lay_gems(
    map: &Map,
    decor: &mut [Decor],
    gems: impl Iterator<Item = (Pos, MaterialId)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, gem) in gems.filter(|(p, _)| p.z == z) {
        if let Some(part) = &mut decor[(p.y * sx + p.x) as usize].part {
            part.gem = Some(gem);
        }
    }
}

/// Lays the blood on level `z` in `decor`.
pub fn lay_blood(
    map: &Map,
    decor: &mut [Decor],
    blood: impl Iterator<Item = (Pos, sim::BloodLook)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, look) in blood.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].blood = Some(look);
    }
}

/// Adds stockpile tiles and goods on level `z` to `decor`.
pub fn lay_ground(
    map: &Map,
    decor: &mut [Decor],
    stockpile: impl Iterator<Item = Pos>,
    piles: impl Iterator<Item = (Pos, Goods)>,
    z: i32,
) {
    let sx = map.size().0;
    let at = |p: Pos| (p.y * sx + p.x) as usize;
    for p in stockpile.filter(|p| p.z == z) {
        decor[at(p)].stockpile = true;
    }
    for (p, goods) in piles.filter(|(p, _)| p.z == z) {
        decor[at(p)].goods = Some(goods);
    }
}

/// Says what the ground is like on every tile.
pub fn lay_lands(map: &Map, decor: &mut [Decor], lands: &Lands) {
    let sx = map.size().0;
    for (i, d) in (0..).zip(decor) {
        d.turf = lands.at(i % sx, i / sx);
    }
}

/// Says how much snow is left where some was `taken`, seen from level `z`
/// there or down through open air. `deep` lies all around.
pub fn lay_taken_snow<'a>(
    map: &Map,
    decor: &mut [Decor],
    taken: impl Iterator<Item = (&'a Pos, &'a u16)>,
    deep: u16,
    z: i32,
) {
    let sx = map.size().0;
    for (&p, &less) in taken.filter(|(p, _)| p.z <= z) {
        let open = |z: i32| (map.get(Pos { z, ..p })).is_some_and(|t| t.shape() == Shape::Open);
        if (p.z + 1..=z).all(open) {
            decor[(p.y * sx + p.x) as usize].snow = Some(crate::year::cover(deep - less));
        }
    }
}

/// Draws level `z` into `out`, which holds `width * px` by `height * px`
/// RGBA pixels for the art's `px`, top row first.
#[cfg(test)]
pub fn draw_level(art: &dyn Art, map: &Map, decor: &[Decor], z: i32, out: &mut [u8]) {
    let (sx, sy, _) = map.size();
    let row = (sx * art.px()) as usize;
    assert_eq!(out.len(), row * (sy * art.px()) as usize * 4);
    let tiles = (0..sy).flat_map(|y| (0..sx).map(move |x| (x, y, x, y)));
    draw_tiles(art, map, decor, (z, false), tiles, row, out);
}

/// Draws one chunk column of level `z` into `out`, which holds
/// `CHUNK * px` square RGBA pixels for the art's `px`, top row first. With
/// `deep`, open air shows the first level below that is not open, darker
/// the further down it is (see [`DEEP_SHADE`]).
pub fn draw_chunk(
    art: &dyn Art,
    map: &Map,
    decor: &[Decor],
    z: i32,
    deep: bool,
    (cx, cy): (i32, i32),
    out: &mut [u8],
) {
    let row = (CHUNK * art.px()) as usize;
    assert_eq!(out.len(), row * row * 4);
    let tiles = (0..CHUNK)
        .flat_map(|ly| (0..CHUNK).map(move |lx| (cx * CHUNK + lx, cy * CHUNK + ly, lx, ly)));
    draw_tiles(art, map, decor, (z, deep), tiles, row, out);
}

/// Leaves room in a chunk drawn by [`draw_chunk`] for moving water, as
/// [`Art::part_water`] does in a tile; false where there is none.
pub fn part_chunk_water(
    art: &dyn Art,
    map: &Map,
    decor: &[Decor],
    (z, deep): (i32, bool),
    (cx, cy): (i32, i32),
    out: &mut [u8],
) -> bool {
    let (sx, px) = (map.size().0, art.px() as usize);
    let row = CHUNK as usize * px;
    let mut tile = vec![[0; 4]; px * px];
    let mut any = false;
    for i in 0..CHUNK * CHUNK {
        let (lx, ly) = (i % CHUNK, i / CHUNK);
        let (x, y) = (cx * CHUNK + lx, cy * CHUNK + ly);
        let p = Pos::new(x, y, z);
        let here = decor[(y * sx + x) as usize];
        let (from, marks, shade) = match deep.then(|| deep_target(map, p)).flatten() {
            Some((far, depth)) => (far, below(here), DEEP_SHADE[depth - 1]),
            None => (p, here, 100),
        };
        if !art.part_water(map, marks, from, &mut tile) {
            continue;
        }
        any = true;
        for (i, c) in tile.iter().enumerate() {
            let (dx, dy) = (lx as usize * px + i % px, ly as usize * px + i / px);
            let o = (dy * row + dx) * 4;
            out[o..o + 4].copy_from_slice(&dimmed(*c, shade));
        }
    }
    any
}

/// `percent` of a pixel as bright, and of the water to add to it.
pub(crate) fn dimmed([r, g, b, a]: [u8; 4], percent: u32) -> [u8; 4] {
    let part = |v: u8| (u32::from(v) * percent / 100) as u8;
    [part(r), part(g), part(b), 255 - part(255 - a)]
}

/// How many levels down the deep view looks through open air, and what
/// percent of its brightness the level found at 1, 2, ... levels down keeps.
pub(crate) const DEEP_LEVELS: i32 = 4;
const DEEP_SHADE: [u32; DEEP_LEVELS as usize] = [78, 60, 46, 36];

/// Paints each `(x, y, slot_x, slot_y)` tile into its slot of `out`, whose
/// rows are `row` pixels wide.
fn draw_tiles(
    art: &dyn Art,
    map: &Map,
    decor: &[Decor],
    (z, deep): (i32, bool),
    tiles: impl Iterator<Item = (i32, i32, i32, i32)>,
    row: usize,
    out: &mut [u8],
) {
    let (sx, px) = (map.size().0, art.px());
    let mut tile = vec![[0; 3]; (px * px) as usize];
    for (x, y, slot_x, slot_y) in tiles {
        let here = decor[(y * sx + x) as usize];
        art.paint(map, here, Pos::new(x, y, z), &mut tile);
        if let Some((far, depth)) = deep.then(|| deep_target(map, Pos::new(x, y, z))).flatten() {
            show_deeper(art, map, (far, depth), below(here), &mut tile);
        }
        for (i, c) in tile.iter().enumerate() {
            let (dx, dy) = (i as i32 % px, i as i32 / px);
            let o = ((slot_y * px + dy) as usize * row + (slot_x * px + dx) as usize) * 4;
            out[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// For known open air `p`, the first level under it within [`DEEP_LEVELS`]
/// that is known and not open, and how many levels down it is.
fn deep_target(map: &Map, p: Pos) -> Option<(Pos, usize)> {
    if !map
        .get(p)
        .is_some_and(|t| t.revealed() && t.shape() == Shape::Open)
    {
        return None;
    }
    for d in 1..=DEEP_LEVELS {
        let q = p.offset(0, 0, -d);
        let t = map.get(q).filter(|t| t.revealed())?;
        if t.shape() != Shape::Open {
            return Some((q, d as usize));
        }
    }
    None
}

/// What is known of a level seen down through the open air at `here`.
fn below(here: Decor) -> Decor {
    Decor {
        turf: here.turf,
        snow: here.snow,
        ..Decor::default()
    }
}

/// Replaces `tile`, which shows `far` only dimly, with `far` as it looks
/// from above, darker the more levels `depth` it lies down.
fn show_deeper(
    art: &dyn Art,
    map: &Map,
    (far, depth): (Pos, usize),
    decor: Decor,
    tile: &mut [Rgb],
) {
    art.paint(map, decor, far, tile);
    for c in tile.iter_mut() {
        *c = c.map(|v| (u32::from(v) * DEEP_SHADE[depth - 1] / 100) as u8);
    }
}

/// The tile, the tile below, their surroundings and the things drawn
/// over them. Equal keys draw equal pixels.
type TileKey = (u32, u32, u32, u8, u32, Decor);

/// Remembers what each tile of one level looked like when last drawn, so
/// only chunks with a changed tile are redrawn.
#[derive(Default)]
pub struct LevelCache {
    z: Option<(i32, bool)>,
    keys: Vec<TileKey>,
}

impl LevelCache {
    /// Chunk columns of level `z` with any tile that changed since the
    /// last call, in row order. A new level, or turning `deep` on or off,
    /// makes every chunk dirty. With `deep` a tile also counts the two
    /// levels under its open air.
    pub fn dirty_chunks(
        &mut self,
        map: &Map,
        decor: &[Decor],
        z: i32,
        deep: bool,
    ) -> Vec<(i32, i32)> {
        let (sx, sy, _) = map.size();
        let fresh = self.z != Some((z, deep)) || self.keys.len() != (sx * sy) as usize;
        if fresh {
            self.z = Some((z, deep));
            self.keys = vec![(0, 0, 0, 0, 0, Decor::default()); (sx * sy) as usize];
        }
        let (cw, ch) = (sx / CHUNK, sy / CHUNK);
        let mut dirty = vec![fresh; (cw * ch) as usize];
        for ty in 0..sy {
            for tx in 0..sx {
                let i = (ty * sx + tx) as usize;
                let p = Pos::new(tx, ty, z);
                let tile = map.get(p).expect("inside the map");
                let below = map.get(p.down());
                let water = if tile.revealed() && tile.shape() == Shape::Liquid {
                    shore_banks(map, p)
                } else if tile.revealed()
                    && tile.shape() == Shape::Open
                    && below.is_some_and(|t| t.revealed() && t.shape() == Shape::Liquid)
                {
                    shore_banks(map, p.down())
                } else {
                    0
                };
                let far = deep
                    .then(|| deep_target(map, p))
                    .flatten()
                    .map_or(0, |(q, d)| deep_bits(map, q).wrapping_mul(7) + d as u32);
                let key = (
                    tile.bits(),
                    below.map_or(0, Tile::bits),
                    Around::of(map, p).bits(),
                    water,
                    far,
                    decor[i],
                );
                if self.keys[i] != key {
                    self.keys[i] = key;
                    dirty[((ty / CHUNK) * cw + tx / CHUNK) as usize] = true;
                }
            }
        }
        (0..ch)
            .flat_map(|cy| (0..cw).map(move |cx| (cx, cy)))
            .filter(|&(cx, cy)| dirty[(cy * cw + cx) as usize])
            .collect()
    }
}

/// What the deep view shows of the level tile `p`: the tile, its
/// surroundings and its shore.
fn deep_bits(map: &Map, p: Pos) -> u32 {
    let tile = map.get(p).map_or(0, Tile::bits);
    let shore = if map.get(p).is_some_and(|t| t.shape() == Shape::Liquid) {
        u32::from(shore_banks(map, p))
    } else {
        0
    };
    let mix = tile
        .wrapping_mul(31)
        .wrapping_add(Around::of(map, p).bits());
    mix.wrapping_mul(31).wrapping_add(shore)
}

/// World-space centre of a chunk column's image, matching [`tile_center`].
pub fn chunk_center(map_size: (i32, i32, i32), cx: i32, cy: i32) -> (f32, f32) {
    let (x0, y0) = tile_center(map_size, cx * CHUNK, cy * CHUNK);
    let (x1, y1) = tile_center(map_size, cx * CHUNK + CHUNK - 1, cy * CHUNK + CHUNK - 1);
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
}

/// World-space centre of a tile, with the map image centred on the origin
/// and y pointing up on screen.
pub fn tile_center(map_size: (i32, i32, i32), x: i32, y: i32) -> (f32, f32) {
    let (w, h) = ((map_size.0 * TILE) as f32, (map_size.1 * TILE) as f32);
    let t = TILE as f32;
    (
        x as f32 * t + t / 2.0 - w / 2.0,
        h / 2.0 - (y as f32 * t + t / 2.0),
    )
}

/// Tile under a world-space point, if it is on the map.
pub fn tile_at(map_size: (i32, i32, i32), wx: f32, wy: f32) -> Option<(i32, i32)> {
    let (w, h) = ((map_size.0 * TILE) as f32, (map_size.1 * TILE) as f32);
    let x = ((wx + w / 2.0) / TILE as f32).floor() as i32;
    let y = ((h / 2.0 - wy) / TILE as f32).floor() as i32;
    ((0..map_size.0).contains(&x) && (0..map_size.1).contains(&y)).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Rng;

    /// Two pixels a tile: walls white, everything else black.
    struct Flat;

    impl Art for Flat {
        fn px(&self) -> i32 {
            2
        }
        fn paint(&self, map: &Map, _: Decor, p: Pos, tile: &mut [Rgb]) {
            let wall = map.get(p).is_some_and(|t| t.shape() == Shape::Wall);
            tile.fill(if wall { [255; 3] } else { [0; 3] });
        }
        fn sprite_px(&self) -> usize {
            1
        }
        fn citizen(&self, _: CitizenLook) -> Vec<u8> {
            vec![255; 4]
        }
        fn animal(&self, _: Species, _: bool) -> Vec<u8> {
            vec![255; 4]
        }
        fn monster(&self, _: MonsterLook) -> Vec<u8> {
            vec![255; 4]
        }
    }

    #[test]
    fn another_art_draws_chunks_at_its_own_pixel_size() {
        let mut map = Map::layered(2, 1, 1, 8, &mut Rng::new(1));
        let (x, y) = (CHUNK + 3, 5);
        map.set(
            Pos::new(x, y, 8),
            sim::Tile::new(material::STONE, Shape::Wall),
        );
        let decor = vec![Decor::default(); (map.size().0 * map.size().1) as usize];
        let side = (CHUNK * Flat.px()) as usize;
        let mut out = vec![7; side * side * 4];
        draw_chunk(&Flat, &map, &decor, 8, false, (1, 0), &mut out);
        let at = |px: usize, py: usize| out[(py * side + px) * 4];
        let (lx, ly) = ((x - CHUNK) as usize * 2, y as usize * 2);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(at(lx + dx, ly + dy), 255);
        }
        assert_eq!(at(lx + 2, ly), 0);
        assert_eq!(at(lx - 1, ly), 0);
        assert!(out.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn trees_side_by_side_never_share_a_form_and_every_form_turns_up() {
        let mut seen = std::collections::BTreeSet::new();
        for y in 0..32 {
            for x in 0..32 {
                let p = Pos::new(x, y, 5);
                let form = tree_form(p);
                assert!(form < TREE_FORMS);
                assert_eq!(form, tree_form(p.offset(0, 0, 3)));
                seen.insert(form);
                for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
                    assert_ne!(form, tree_form(p.offset(dx, dy, 0)), "{p:?}");
                }
            }
        }
        assert_eq!(seen.len(), usize::from(TREE_FORMS));
    }

    #[test]
    fn all_the_levels_of_one_tree_share_its_form() {
        let mut w = sim::World::new(Map::layered(1, 1, 1, 5, &mut Rng::new(3)));
        let bases = [Pos::new(2, 2, 5), Pos::new(3, 2, 5), Pos::new(2, 3, 5)];
        for at in bases {
            w.submit(sim::Command::PlantTree { at, grown: true });
        }
        w.apply_pending();
        let parts: Vec<_> = w.tree_parts().collect();
        assert_eq!(parts.len(), bases.len() * usize::from(sim::TREE_HEIGHT));
        for (p, part, marked) in parts {
            let look = TreeLook::of(&w, p, part, marked);
            assert_eq!(look.form, tree_form(Pos::new(p.x, p.y, 5)), "{p:?}");
            assert_eq!(look, TreeLook::of(&w, p, part, marked));
        }
    }

    #[test]
    fn shoreline_changes_invalidate_the_water_chunk_across_a_boundary() {
        let open = Tile::new(material::AIR, Shape::Open).with_revealed(true);
        let bank = Tile::new(material::SOIL, Shape::Floor);
        let water = Tile::new(material::WATER, Shape::Liquid).with_revealed(true);
        let mut map = Map::new(3, 1, 1, open);
        let p = Pos::new(CHUNK - 1, 4, 2);
        let east = p.offset(1, 0, 0);
        map.set(p, water);
        map.set(east, bank);
        let decor = vec![Decor::default(); (3 * CHUNK * CHUNK) as usize];
        let mut cache = LevelCache::default();
        assert_eq!(cache.dirty_chunks(&map, &decor, p.z, false).len(), 3);
        assert!(cache.dirty_chunks(&map, &decor, p.z, false).is_empty());
        map.set(east, bank.with_revealed(true));
        assert_eq!(
            cache.dirty_chunks(&map, &decor, p.z, false),
            [(0, 0), (1, 0)]
        );
    }

    #[test]
    fn a_grown_tree_draws_a_part_on_every_level_and_the_level_below_ghosts_it() {
        let mut w = sim::World::new(Map::layered(1, 1, 1, 5, &mut Rng::new(3)));
        let base = Pos::new(2, 2, 5);
        w.submit(sim::Command::PlantTree {
            at: base,
            grown: true,
        });
        w.apply_pending();
        let map = w.map();
        let sx = map.size().0;
        let cell = (base.y * sx + base.x) as usize;
        let looks = |z| {
            let mut decor = vec![Decor::default(); (sx * map.size().1) as usize];
            let trees = w.tree_parts().map(|(p, part, marked)| {
                let cave = false;
                let wood = sim::material::WOOD;
                (
                    p,
                    TreeLook {
                        part,
                        marked,
                        cave,
                        wood,
                        form: 0,
                    },
                )
            });
            lay_trees(map, &mut decor, trees, z);
            lay_trees_above(
                map,
                &mut decor,
                w.tree_parts().map(|(p, part, _)| (p, part, false)),
                z,
            );
            (decor[cell].tree, decor[cell].ghost)
        };
        let parts: Vec<_> = (0..i32::from(sim::TREE_HEIGHT))
            .map(|l| looks(5 + l).0.expect("a tree part on this level").part)
            .collect();
        assert_eq!(parts.len(), usize::from(sim::TREE_HEIGHT));
        for (i, a) in parts.iter().enumerate() {
            assert!(parts[i + 1..].iter().all(|b| a != b));
        }
        assert_eq!(looks(5 + i32::from(sim::TREE_HEIGHT)).0, None);
        assert_eq!(
            looks(4).1,
            Some(Ghost::Tree(parts[0], false)),
            "seen from below"
        );
        assert_eq!(looks(5).1, Some(Ghost::Tree(parts[1], false)));
    }

    #[test]
    fn the_ghost_is_the_built_walls_floors_and_plans_one_level_up() {
        let stone = Tile::new(material::STONE, Shape::Wall);
        let mut map = Map::new(1, 1, 1, stone);
        let built = |m, shape| Tile::new(m, shape);
        map.set(Pos::new(1, 0, 3), built(material::BLOCK, Shape::Wall));
        map.set(Pos::new(2, 0, 3), built(material::WOOD, Shape::Floor));
        map.set(Pos::new(3, 0, 3), built(material::WOOD, Shape::Ramp));
        map.set(Pos::new(4, 0, 3), built(material::WOOD, Shape::Open));
        map.set(Pos::new(1, 0, 4), built(material::BLOCK, Shape::Wall));
        let sx = map.size().0;
        let mut decor = vec![Decor::default(); (sx * map.size().1) as usize];
        let plans = [Pos::new(1, 0, 3), Pos::new(5, 0, 3), Pos::new(6, 0, 4)];
        lay_above(&map, &mut decor, plans.into_iter(), 2);
        let ghost = |x: usize| decor[x].ghost;
        assert_eq!(
            [1, 2, 3, 4, 5, 6, 0].map(ghost),
            [
                Some(Ghost::Wall),
                Some(Ghost::Floor),
                Some(Ghost::Floor),
                None,
                Some(Ghost::Plan),
                None,
                None
            ]
        );
    }

    #[test]
    fn plans_on_other_levels_mark_up_or_down_and_never_this_level() {
        let map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        let mut decor = vec![Decor::default(); (map.size().0 * map.size().1) as usize];
        let plans = [Pos::new(0, 0, 5), Pos::new(1, 0, 1), Pos::new(2, 0, 3)];
        lay_elsewhere(&map, &mut decor, plans.into_iter(), 3);
        let at = |decor: &[Decor], x: usize| (decor[x].up, decor[x].down);
        assert_eq!(
            [0, 1, 2, 3].map(|x| at(&decor, x)),
            [(true, false), (false, true), (false, false), (false, false)]
        );
        let both = [Pos::new(0, 0, 5), Pos::new(0, 0, 1)];
        lay_elsewhere(&map, &mut decor, both.into_iter(), 3);
        assert_eq!(at(&decor, 0), (true, true));
    }

    #[test]
    fn tile_world_round_trip() {
        let size = (64, 48, 16);
        for (x, y) in [(0, 0), (63, 47), (10, 20)] {
            let (wx, wy) = tile_center(size, x, y);
            assert_eq!(tile_at(size, wx, wy), Some((x, y)));
        }
        let (wx, wy) = tile_center(size, 0, 0);
        assert_eq!(tile_at(size, wx - TILE as f32, wy), None);
    }

    #[test]
    fn goods_fill_rounds_up_per_ten_units_and_caps_at_four() {
        assert_eq!(Goods::new(material::STONE, 0), None);
        let fill = |n| Goods::new(material::STONE, n).unwrap().fill;
        assert_eq!(
            [fill(1), fill(10), fill(11), fill(40), fill(400)],
            [1, 1, 2, 4, 4]
        );
    }

    /// One chunk of ground at level 8 with a hill to level 10 over its left
    /// half and a pit dug into the flat right half, all known.
    fn relief() -> Map {
        let mut map = Map::layered(1, 1, 1, 8, &mut Rng::new(1));
        let soil = Tile::new(material::SOIL, Shape::Floor);
        let stone = Tile::new(material::STONE, Shape::Wall);
        for y in 0..CHUNK {
            for x in 0..CHUNK / 2 {
                map.set(Pos::new(x, y, 8), stone);
                map.set(Pos::new(x, y, 9), stone);
                map.set(Pos::new(x, y, 10), soil);
            }
        }
        for y in 4..9 {
            for x in 10..14 {
                map.set(Pos::new(x, y, 8), Tile::new(material::AIR, Shape::Open));
            }
        }
        let all: Vec<Pos> = (0..map.volume()).map(|i| map.pos_of(i)).collect();
        for p in all {
            let t = map.get(p).unwrap();
            map.set(p, t.with_revealed(true));
        }
        map
    }

    fn baked_chunk(map: &Map, z: i32, deep: bool) -> Vec<u8> {
        let art = Baked::new();
        let decor = vec![Decor::default(); (CHUNK * CHUNK) as usize];
        let side = (CHUNK * art.px()) as usize;
        let mut out = vec![0; side * side * 4];
        draw_chunk(&art, map, &decor, z, deep, (0, 0), &mut out);
        out
    }

    fn changed(a: &[u8], b: &[u8]) -> usize {
        a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count()
    }

    #[test]
    fn the_deep_view_changes_a_normal_surface_view_over_pits_and_cliffs() {
        let map = relief();
        for z in [8, 9, 10, 11] {
            let (off, on) = (baked_chunk(&map, z, false), baked_chunk(&map, z, true));
            assert!(changed(&off, &on) > 0, "z {z}: deep on looks like off");
        }
    }

    #[test]
    #[ignore = "writes pictures to $I62_OUT"]
    fn dump_the_deep_view() {
        let dir = std::path::PathBuf::from(std::env::var("I62_OUT").unwrap());
        let map = relief();
        for z in [8, 9, 10, 11] {
            let (off, on) = (baked_chunk(&map, z, false), baked_chunk(&map, z, true));
            let side = (CHUNK * Baked::new().px()) as usize;
            let diff: Vec<u8> = off
                .chunks(4)
                .zip(on.chunks(4))
                .flat_map(|(p, q)| {
                    if p != q {
                        [255, 0, 255, 255]
                    } else {
                        [0, 0, 0, 255]
                    }
                })
                .collect();
            for (name, img) in [("off", &off), ("on", &on), ("diff", &diff)] {
                let mut c = preview::Canvas::new(side, side);
                c.blit((0, 0), img, side, 1, false);
                c.save(&dir.join(format!("z{z}_{name}.png")));
            }
            let art = Baked::new();
            let decor = vec![Decor::default(); (CHUNK * CHUNK) as usize];
            let mut out = vec![0; side * side * 4];
            for deep in [false, true] {
                let t = std::time::Instant::now();
                for _ in 0..50 {
                    draw_chunk(&art, &map, &decor, z, deep, (0, 0), &mut out);
                }
                println!("z {z} deep {deep}: {:?} a chunk", t.elapsed() / 50);
            }
            println!(
                "z {z}: {} of {} pixels changed",
                changed(&off, &on),
                side * side
            );
        }
    }

    fn open_over_open(wall_below: bool) -> Map {
        let open = Tile::new(material::AIR, Shape::Open).with_revealed(true);
        let mut map = Map::new(1, 1, 1, open);
        for y in 0..CHUNK {
            for x in 0..CHUNK {
                let wall = Tile::new(material::STONE, Shape::Wall).with_revealed(wall_below);
                map.set(Pos::new(x, y, 1), wall);
            }
        }
        map
    }

    /// Open air grey 100, walls white, the rest black.
    struct Grey;

    impl Art for Grey {
        fn px(&self) -> i32 {
            2
        }
        fn paint(&self, map: &Map, _: Decor, p: Pos, tile: &mut [Rgb]) {
            tile.fill(match map.get(p).map(|t| t.shape()) {
                Some(Shape::Open) => [100; 3],
                Some(Shape::Wall) => [255; 3],
                _ => [0; 3],
            });
        }
        fn sprite_px(&self) -> usize {
            1
        }
        fn citizen(&self, _: CitizenLook) -> Vec<u8> {
            vec![255; 4]
        }
        fn animal(&self, _: Species, _: bool) -> Vec<u8> {
            vec![255; 4]
        }
        fn monster(&self, _: MonsterLook) -> Vec<u8> {
            vec![255; 4]
        }
    }

    fn drawn(map: &Map, z: i32, deep: bool) -> Vec<u8> {
        let decor = vec![Decor::default(); (CHUNK * CHUNK) as usize];
        let side = (CHUNK * Grey.px()) as usize;
        let mut out = vec![0; side * side * 4];
        draw_chunk(&Grey, map, &decor, z, deep, (0, 0), &mut out);
        out
    }

    #[test]
    fn the_deep_view_shows_the_first_solid_level_down_darker_the_further_it_is() {
        let map = open_over_open(true);
        let flat = drawn(&map, 3, false);
        assert!(flat.chunks(4).all(|p| p[..3] == [100; 3]));
        let shade = |depth: usize| (255 * DEEP_SHADE[depth - 1] / 100) as u8;
        for (z, depth) in [(2, 1), (3, 2), (4, 3), (5, 4)] {
            let deep = drawn(&map, z, true);
            assert!(
                deep.chunks(4)
                    .all(|p| p[..3] == [shade(depth); 3] && p[3] == 255),
                "z {z}"
            );
            assert_ne!(deep, drawn(&map, z, false));
        }
        assert!(shade(2) < shade(1) && shade(4) < shade(3));
        assert_eq!(
            drawn(&map, 6, true),
            drawn(&map, 6, false),
            "it looks no further than DEEP_LEVELS"
        );
        let hidden = open_over_open(false);
        assert_eq!(
            drawn(&hidden, 3, true),
            drawn(&hidden, 3, false),
            "unknown ground stays hidden"
        );
        let mut gap = open_over_open(true);
        gap.set(Pos::new(0, 0, 2), Tile::new(material::AIR, Shape::Open));
        let (off, on) = (drawn(&gap, 3, false), drawn(&gap, 3, true));
        assert_eq!(
            off[..8],
            on[..8],
            "an unknown level in the way ends the look"
        );
        assert_ne!(off[8..16], on[8..16]);
        assert_eq!(
            drawn(&map, 1, true),
            drawn(&map, 1, false),
            "walls hide what is under them"
        );
    }

    #[test]
    fn the_deep_cache_notices_the_far_level_only_when_the_deep_view_is_on() {
        let mut map = open_over_open(true);
        let decor = vec![Decor::default(); (CHUNK * CHUNK) as usize];
        for deep in [false, true] {
            let mut cache = LevelCache::default();
            assert_eq!(cache.dirty_chunks(&map, &decor, 3, deep), [(0, 0)]);
            assert!(cache.dirty_chunks(&map, &decor, 3, deep).is_empty());
            let at = Pos::new(4, 4, 1);
            map.set(
                at,
                Tile::new(material::SOIL, Shape::Floor).with_revealed(true),
            );
            let now = cache.dirty_chunks(&map, &decor, 3, deep);
            assert_eq!(now.len(), usize::from(deep), "deep {deep}");
            map.set(
                at,
                Tile::new(material::STONE, Shape::Wall).with_revealed(true),
            );
            cache.dirty_chunks(&map, &decor, 3, deep);
        }
        let mut cache = LevelCache::default();
        cache.dirty_chunks(&map, &decor, 3, false);
        assert_eq!(
            cache.dirty_chunks(&map, &decor, 3, true),
            [(0, 0)],
            "toggling redraws"
        );
        assert_eq!(cache.dirty_chunks(&map, &decor, 3, false), [(0, 0)]);
    }
}
