#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32, z: i32) -> Pos {
        Pos { x, y, z }
    }

    pub const fn offset(self, dx: i32, dy: i32, dz: i32) -> Pos {
        Pos::new(self.x + dx, self.y + dy, self.z + dz)
    }

    pub const fn up(self) -> Pos {
        self.offset(0, 0, 1)
    }

    pub const fn down(self) -> Pos {
        self.offset(0, 0, -1)
    }

    /// Same z-level and within one tile horizontally, diagonals included.
    pub fn touches_horizontally(self, other: Pos) -> bool {
        self != other
            && self.z == other.z
            && (self.x - other.x).abs() <= 1
            && (self.y - other.y).abs() <= 1
    }
}
