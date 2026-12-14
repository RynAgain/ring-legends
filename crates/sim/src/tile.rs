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
}

impl Shape {
    fn from_bits(bits: u32) -> Shape {
        match bits {
            1 => Shape::Wall,
            2 => Shape::Floor,
            3 => Shape::Stair,
            4 => Shape::Ramp,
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

    /// Light passes through it to the tile below.
    pub fn see_through_down(self) -> bool {
        matches!(self.shape(), Shape::Open | Shape::Stair)
    }

    pub fn walkable(self) -> bool {
        matches!(self.shape(), Shape::Floor | Shape::Stair | Shape::Ramp)
    }

    pub fn bits(self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn only_floor_and_stair_are_walkable() {
        assert!(Tile::new(material::STONE, Shape::Floor).walkable());
        assert!(Tile::new(material::STONE, Shape::Stair).walkable());
        assert!(Tile::new(material::STONE, Shape::Ramp).walkable());
        assert!(!Tile::new(material::STONE, Shape::Wall).walkable());
        assert!(!Tile::new(material::AIR, Shape::Open).walkable());
    }
}
