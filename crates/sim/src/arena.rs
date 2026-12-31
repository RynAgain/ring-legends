//! The arena: a bare sandbox world for trying things out, with a few
//! citizens and a stock of building goods. The `arena` tool and the title
//! screen's Arena both start from it.

use crate::{CHUNK, Command, Map, Pos, Rng, World, material};

/// The level the arena's ground is on.
pub const ARENA_SURFACE: i32 = 20;
const ARENA_DEPTH: i32 = 2;
const ARENA_SEED: u64 = 0xa7e1_a5a7_1d0c_0de5;
const CITIZENS: i32 = 4;
const STOCK: u16 = 400;

/// Where the arena's centre is, on the ground.
pub fn arena_middle(chunks: i32) -> Pos {
    Pos::new(chunks * CHUNK / 2, chunks * CHUNK / 2, ARENA_SURFACE)
}

/// A world of `chunks` by `chunks` chunks with level ground, `CITIZENS`
/// citizens and the goods to build with in a heap beside them.
pub fn arena_world(chunks: i32) -> World {
    let mut rng = Rng::new(ARENA_SEED);
    let map = Map::layered(chunks, chunks, ARENA_DEPTH, ARENA_SURFACE, &mut rng);
    let mut world = World::new(map);
    let middle = arena_middle(chunks);
    for i in 0..CITIZENS {
        world.submit(Command::SpawnCitizen {
            at: Pos::new(middle.x + i, middle.y, middle.z),
        });
    }
    let heap = Pos::new(middle.x, middle.y + 3, middle.z);
    for material in [
        material::BLOCK,
        material::PLANKS,
        material::WOOD,
        material::IRON_BAR,
        material::FOOD,
        material::DRINK,
    ] {
        world.submit(Command::AddGoods {
            at: heap,
            material,
            amount: STOCK,
        });
    }
    world
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arena_is_the_same_world_every_time_with_four_citizens_and_stock() {
        let (a, b) = (arena_world(3), arena_world(3));
        assert_eq!(a.state_hash(), b.state_hash());
        let mut w = arena_world(3);
        w.apply_pending();
        assert_eq!(w.citizens().iter().count(), 4);
        assert!(w.stock(material::FOOD) >= u32::from(STOCK));
        assert!(w.stock(material::DRINK) >= u32::from(STOCK));
        assert_eq!(arena_middle(3).z, ARENA_SURFACE);
    }

    #[test]
    fn the_arena_steps_without_breaking_an_invariant() {
        let mut w = arena_world(3);
        for _ in 0..300 {
            w.step();
            w.check_invariants().unwrap();
        }
        assert_eq!(w.tick(), 300);
    }
}
