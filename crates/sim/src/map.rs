use crate::{Pos, Rng, Shape, Tile, material};

/// Chunk edge length in tiles. Chunks are 16x16x16.
pub const CHUNK: i32 = 16;
const CHUNK_VOLUME: usize = (CHUNK * CHUNK * CHUNK) as usize;

/// 3D tile map stored chunk by chunk, so a chunk's tiles are contiguous.
#[derive(Debug, Clone)]
pub struct Map {
    chunks: (i32, i32, i32),
    tiles: Vec<Tile>,
    version: u64,
}

impl Map {
    pub fn new(chunks_x: i32, chunks_y: i32, chunks_z: i32, fill: Tile) -> Map {
        assert!(chunks_x > 0 && chunks_y > 0 && chunks_z > 0);
        let count = (chunks_x * chunks_y * chunks_z) as usize;
        Map {
            chunks: (chunks_x, chunks_y, chunks_z),
            tiles: vec![fill; count * CHUNK_VOLUME],
            version: 0,
        }
    }

    /// Air above `surface_z`, a soil floor at it, stone with ore veins below.
    pub fn layered(
        chunks_x: i32,
        chunks_y: i32,
        chunks_z: i32,
        surface_z: i32,
        rng: &mut Rng,
    ) -> Map {
        let mut map = Map::new(
            chunks_x,
            chunks_y,
            chunks_z,
            Tile::new(material::AIR, Shape::Open),
        );
        let (sx, sy, sz) = map.size();
        assert!((0..sz).contains(&surface_z));
        for z in 0..=surface_z {
            for y in 0..sy {
                for x in 0..sx {
                    let tile = if z == surface_z {
                        Tile::new(material::SOIL, Shape::Floor)
                    } else if rng.chance(0.03) {
                        Tile::new(material::ORE, Shape::Wall)
                    } else {
                        Tile::new(material::STONE, Shape::Wall)
                    };
                    map.set(Pos::new(x, y, z), tile);
                }
            }
        }
        map
    }

    /// Size in tiles.
    pub fn size(&self) -> (i32, i32, i32) {
        (
            self.chunks.0 * CHUNK,
            self.chunks.1 * CHUNK,
            self.chunks.2 * CHUNK,
        )
    }

    pub fn volume(&self) -> usize {
        self.tiles.len()
    }

    pub fn contains(&self, p: Pos) -> bool {
        let (sx, sy, sz) = self.size();
        (0..sx).contains(&p.x) && (0..sy).contains(&p.y) && (0..sz).contains(&p.z)
    }

    pub fn index(&self, p: Pos) -> Option<usize> {
        if !self.contains(p) {
            return None;
        }
        let (cx, cy, cz) = (p.x / CHUNK, p.y / CHUNK, p.z / CHUNK);
        let (lx, ly, lz) = (p.x % CHUNK, p.y % CHUNK, p.z % CHUNK);
        let chunk = ((cz * self.chunks.1 + cy) * self.chunks.0 + cx) as usize;
        let local = ((lz * CHUNK + ly) * CHUNK + lx) as usize;
        Some(chunk * CHUNK_VOLUME + local)
    }

    pub fn pos_of(&self, index: usize) -> Pos {
        let chunk = (index / CHUNK_VOLUME) as i32;
        let local = (index % CHUNK_VOLUME) as i32;
        let cx = chunk % self.chunks.0;
        let cy = (chunk / self.chunks.0) % self.chunks.1;
        let cz = chunk / (self.chunks.0 * self.chunks.1);
        Pos::new(
            cx * CHUNK + local % CHUNK,
            cy * CHUNK + (local / CHUNK) % CHUNK,
            cz * CHUNK + local / (CHUNK * CHUNK),
        )
    }

    pub fn get(&self, p: Pos) -> Option<Tile> {
        self.index(p).map(|i| self.tiles[i])
    }

    pub fn set(&mut self, p: Pos, tile: Tile) {
        let i = self.index(p).expect("set outside the map");
        if self.tiles[i] != tile {
            self.tiles[i] = tile;
            self.version += 1;
        }
    }

    /// Changes whenever any tile changes, so clients know when to redraw.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn walkable(&self, p: Pos) -> bool {
        self.get(p).is_some_and(Tile::walkable)
    }

    pub fn tiles(&self) -> &[Tile] {
        &self.tiles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_and_pos_round_trip_across_chunks() {
        let map = Map::new(3, 2, 2, Tile::default());
        let (sx, sy, sz) = map.size();
        assert_eq!((sx, sy, sz), (48, 32, 32));
        let mut seen = vec![false; map.volume()];
        for z in 0..sz {
            for y in 0..sy {
                for x in 0..sx {
                    let p = Pos::new(x, y, z);
                    let i = map.index(p).unwrap();
                    assert!(!seen[i], "two positions share index {i}");
                    seen[i] = true;
                    assert_eq!(map.pos_of(i), p);
                }
            }
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn out_of_bounds_is_none() {
        let map = Map::new(1, 1, 1, Tile::default());
        assert_eq!(map.get(Pos::new(-1, 0, 0)), None);
        assert_eq!(map.get(Pos::new(0, 16, 0)), None);
        assert!(!map.walkable(Pos::new(0, 0, 99)));
    }

    #[test]
    fn layered_map_has_surface_floor_and_stone_below() {
        let mut rng = Rng::new(7);
        let map = Map::layered(1, 1, 1, 10, &mut rng);
        assert_eq!(map.get(Pos::new(3, 3, 10)).unwrap().shape(), Shape::Floor);
        assert_eq!(map.get(Pos::new(3, 3, 11)).unwrap().shape(), Shape::Open);
        assert_eq!(map.get(Pos::new(3, 3, 9)).unwrap().shape(), Shape::Wall);
    }
}
