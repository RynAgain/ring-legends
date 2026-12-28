//! What one z-level of the map shows, and the seam to the art that turns
//! it into pixels. Pure code with no Bevy types, so it is unit-tested
//! directly.

mod baked;
mod creature_frames;
mod flora;
mod frames;
pub(crate) mod icons;
mod item_art;
mod pixel;
#[cfg(test)]
mod preview;
#[cfg(test)]
mod showcase;

pub use baked::Baked;
pub use creature_frames::{
    CreaturePose, animal_strip, monster_strip, raider_start, raider_strip, raider_strip_len,
};
pub use frames::{Pose, citizen_frames, citizen_strip};
/// Side of a great beast's drawing.
pub const BEAST_SIDE: usize = pixel::BIG;
pub use pixel::{BED_GHOST, MonsterLook, dig_color, piece_color, zone_color};
use sim::{
    CHUNK, CropKind, DigKind, Furniture, ItemKind, LifeStage, Map, MaterialId, Piece, Pos,
    Priority, Sex, Shape, Species, Tile, Weather, ZoneKind, material,
};

/// A look for the map. Tiles and creatures are drawn only from what the
/// scene says is there, so a tile set or an ASCII look can stand in for
/// [`Baked`].
pub trait Art: Send + Sync {
    /// Pixels per tile edge in this art's images.
    fn px(&self) -> i32;
    /// Paints the tile at `p` into `tile`, `px` by `px` pixels, top row first.
    fn paint(&self, map: &Map, decor: Decor, p: Pos, tile: &mut [Rgb]);
    /// Pixels per creature image edge.
    fn sprite_px(&self) -> usize;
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
    pub const CIVILIAN: [Self; 3] = [Self::Tunic, Self::Apron, Self::Coat];
    pub const ALL: [Self; 6] = [
        Self::Tunic,
        Self::Apron,
        Self::Coat,
        Self::Leather,
        Self::Mail,
        Self::Plate,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CitizenLook {
    pub stage: LifeStage,
    pub folk: Folk,
    pub sex: Sex,
    pub outfit: Outfit,
}

impl CitizenLook {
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
        }
    }

    pub fn colony_variants() -> impl Iterator<Item = Self> {
        Folk::ALL.into_iter().flat_map(|folk| {
            Self::STAGES.into_iter().flat_map(move |stage| {
                Self::SEXES.into_iter().flat_map(move |sex| {
                    Outfit::CIVILIAN.into_iter().map(move |outfit| Self {
                        stage,
                        folk,
                        sex,
                        outfit,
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
                stage: LifeStage::Adult,
                folk,
                sex,
                outfit,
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
            material,
            fill: amount.div_ceil(10).min(4) as u8,
        })
    }
}

/// Everything drawn over a tile besides the tile itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
    /// Rain or snow falling on this tile, which is open to the sky.
    pub weather: Option<Weather>,
    pub goods: Option<Goods>,
    pub piece: Option<Furniture>,
    /// A piece still to be built.
    pub site: Option<Piece>,
    pub zone: Option<ZoneKind>,
    pub plant: Option<PlantLook>,
    pub tree: Option<TreeLook>,
    pub plot: Option<PlotLook>,
    pub item: Option<ItemLook>,
    pub mech: Option<MechLook>,
    /// Where something died under a piston wall.
    pub gore: bool,
    /// What the level above has over this tile, drawn faint.
    pub ghost: Option<Ghost>,
    /// A plan or job on a level above (`up`) or below (`down`) this tile.
    pub up: bool,
    pub down: bool,
}

/// What the level above shows through as a faint outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ghost {
    Wall,
    Floor,
    Plan,
    /// A part of a tree on the level above.
    Tree(sim::TreePart),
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
}

/// A farm plot and what grows on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlotLook {
    pub crop: Option<CropKind>,
    pub ripe: bool,
    /// Fertilized, drawn with darker furrows.
    pub fed: bool,
    /// Not a plot: a floor ordered to be spread with soil.
    pub soil: bool,
}

/// A wild plant: what kind, whether grown, whether its fruit is ripe, the
/// season it is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlantLook {
    pub kind: sim::PlantKind,
    pub grown: bool,
    pub ripe: bool,
    pub season: sim::Season,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TreeLook {
    pub part: sim::TreePart,
    pub marked: bool,
}

impl TreeLook {
    /// A grown tree's crown casts a shadow; a sapling, trunk or branch
    /// does not.
    pub fn shades(&self) -> bool {
        matches!(self.part, sim::TreePart::Whole | sim::TreePart::Crown)
    }
}

pub fn material_name(m: MaterialId) -> &'static str {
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
        material::GOLDGRAIN_SEED => "goldgrain seed",
        material::FLAX_SEED => "flax seed",
        material::HOPVINE_SEED => "hopvine seed",
        material::MIRECAP_SEED => "mirecap spore",
        material::PALEMALT_SEED => "palemalt spore",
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
        material::MYTHRIL => "mythril thread",
        material::AMETHYST => "amethyst",
        material::GARNET => "garnet",
        material::SAPPHIRE => "sapphire",
        material::RUBY => "ruby",
        material::DIAMOND => "diamond",
        material::COPPER_BAR => "copper bar",
        material::TIN_BAR => "tin bar",
        material::IRON_BAR => "iron bar",
        _ => block_name(m),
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
fn shore_banks(map: &Map, p: Pos) -> u8 {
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
    for (p, piece) in pieces.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].piece = Some(piece);
    }
    for (p, piece) in sites.filter(|(p, _)| p.z == z) {
        decor[(p.y * sx + p.x) as usize].site = Some(piece);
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
                if !matches!(t.material(), material::BLOCK | material::WOOD) {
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
    parts: impl Iterator<Item = (Pos, sim::TreePart)>,
    z: i32,
) {
    let sx = map.size().0;
    for (p, part) in parts.filter(|(p, _)| p.z == z + 1) {
        decor[(p.y * sx + p.x) as usize]
            .ghost
            .get_or_insert(Ghost::Tree(part));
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

/// Marks the tiles on level `z` where something was crushed.
pub fn lay_gore(map: &Map, decor: &mut [Decor], gore: impl Iterator<Item = Pos>, z: i32) {
    let sx = map.size().0;
    for p in gore.filter(|p| p.z == z) {
        decor[(p.y * sx + p.x) as usize].gore = true;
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
/// `deep`, open air also shows the level two below (see [`DEEP_SHADE`]).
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

/// How much darker the level two below is drawn, in percent, and how many
/// pixels it sits higher, so it reads as further down.
const DEEP_SHADE: u32 = 60;
const DEEP_LIFT: i32 = 3;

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
        art.paint(
            map,
            decor[(y * sx + x) as usize],
            Pos::new(x, y, z),
            &mut tile,
        );
        if deep && open_down(map, Pos::new(x, y, z)) {
            show_deeper(art, map, Pos::new(x, y, z - 1), &mut tile);
        }
        for (i, c) in tile.iter().enumerate() {
            let (dx, dy) = (i as i32 % px, i as i32 / px);
            let o = ((slot_y * px + dy) as usize * row + (slot_x * px + dx) as usize) * 4;
            out[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// Open air over open air that is known, so the level below it is no
/// longer the last thing to see.
fn open_down(map: &Map, p: Pos) -> bool {
    let open = |t: Option<Tile>| t.is_some_and(|t| t.revealed() && t.shape() == Shape::Open);
    open(map.get(p)) && open(map.get(p.down()))
}

/// Replaces `tile`, which shows the open level `below` dimly, with what
/// `below` itself shows of the level under it: darker and lifted a few
/// pixels. The rows it vacates at the bottom repeat the last one.
fn show_deeper(art: &dyn Art, map: &Map, below: Pos, tile: &mut [Rgb]) {
    let px = art.px();
    let mut far = vec![[0; 3]; (px * px) as usize];
    art.paint(map, Decor::default(), below, &mut far);
    for (i, c) in tile.iter_mut().enumerate() {
        let (dx, dy) = (i as i32 % px, i as i32 / px);
        let from = (dy + DEEP_LIFT).min(px - 1);
        let f = far[(from * px + dx) as usize];
        *c = f.map(|v| (u32::from(v) * DEEP_SHADE / 100) as u8);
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
                let far = if deep && open_down(map, p) {
                    deep_bits(map, p.down())
                } else {
                    0
                };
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

/// What the open tile `p` shows of the level under it: that tile, its
/// surroundings and its shore.
fn deep_bits(map: &Map, p: Pos) -> u32 {
    let under = p.down();
    let tile = map.get(under).map_or(0, Tile::bits);
    let shore = if map.get(under).is_some_and(|t| t.shape() == Shape::Liquid) {
        u32::from(shore_banks(map, under))
    } else {
        0
    };
    let mix = tile
        .wrapping_mul(31)
        .wrapping_add(Around::of(map, under).bits());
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
            let trees = w
                .tree_parts()
                .map(|(p, part, marked)| (p, TreeLook { part, marked }));
            lay_trees(map, &mut decor, trees, z);
            lay_trees_above(
                map,
                &mut decor,
                w.tree_parts().map(|(p, part, _)| (p, part)),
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
        assert_eq!(looks(4).1, Some(Ghost::Tree(parts[0])), "seen from below");
        assert_eq!(looks(5).1, Some(Ghost::Tree(parts[1])));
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
    fn the_deep_view_shows_the_second_level_down_darker_through_open_air_only() {
        let map = open_over_open(true);
        let flat = drawn(&map, 3, false);
        assert!(flat.chunks(4).all(|p| p[..3] == [100; 3]));
        let deep = drawn(&map, 3, true);
        let want = (100 * DEEP_SHADE / 100) as u8;
        assert!(deep.chunks(4).all(|p| p[..3] == [want; 3] && p[3] == 255));
        assert_ne!(flat, deep);
        let mut hidden = open_over_open(true);
        for y in 0..CHUNK {
            for x in 0..CHUNK {
                hidden.set(Pos::new(x, y, 2), Tile::new(material::AIR, Shape::Open));
            }
        }
        assert_eq!(
            drawn(&hidden, 3, true),
            drawn(&hidden, 3, false),
            "unknown ground stays hidden"
        );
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
