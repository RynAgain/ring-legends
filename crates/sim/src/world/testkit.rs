//! Small worlds for the unit tests in the other modules.

use super::{CitizenId, World};
use crate::{Map, PersonId, Pos, Register, Shape, Tile, material};

/// Z of the floor in [`hall`].
pub const Z: i32 = 5;

/// A walled-in floor 40 by 16 at z 5 and z 6, nobody in it.
pub fn hall() -> World {
    let mut map = Map::new(4, 4, 1, Tile::new(material::STONE, Shape::Wall));
    for z in [Z, Z + 1] {
        for y in 0..16 {
            for x in 0..40 {
                map.set(Pos::new(x, y, z), Tile::new(material::STONE, Shape::Floor));
            }
        }
    }
    map.reveal_from([Pos::new(0, 0, Z), Pos::new(0, 0, Z + 1)]);
    World::new(map)
}

/// A citizen off the register at `x`, `y` on the hall floor.
pub fn citizen(w: &mut World, x: i32, y: i32) -> CitizenId {
    w.add_citizen(Pos::new(x, y, Z), None)
}

/// A citizen for each of the first `n` genesis people, in a row.
pub fn folk(w: &mut World, n: usize) -> Vec<(CitizenId, PersonId)> {
    w.people = Register::lineage(7, 1);
    (0..n)
        .map(|i| {
            let p = i as PersonId;
            (w.add_citizen(Pos::new(i as i32, 0, Z), Some(p)), p)
        })
        .collect()
}
