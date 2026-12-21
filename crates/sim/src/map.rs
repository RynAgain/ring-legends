use crate::{MaterialId, Pos, Rng, Shape, Tile, material};

/// Chunk edge length in tiles. Chunks are 16x16x16.
pub const CHUNK: i32 = 16;
const CHUNK_VOLUME: usize = (CHUNK * CHUNK * CHUNK) as usize;
/// One ore vein per this many underground tiles.
pub(crate) const VEIN_EVERY: i32 = 300;
/// Vein length range in tiles, upper bound exclusive.
const VEIN_LENGTH: (i32, i32) = (5, 18);
const VEIN_STEPS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];
const AROUND: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// 3D tile map stored chunk by chunk, so a chunk's tiles are contiguous.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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

    /// Air above `surface_z`, a soil floor at it, stone with winding ore
    /// veins below. Only what can be seen from the sky starts revealed.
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
            let tile = if z == surface_z {
                Tile::new(material::SOIL, Shape::Floor)
            } else {
                Tile::new(material::STONE, Shape::Wall)
            };
            for y in 0..sy {
                for x in 0..sx {
                    map.set(Pos::new(x, y, z), tile);
                }
            }
        }
        if surface_z > 0 {
            let veins = (sx * sy * surface_z / VEIN_EVERY).max(1);
            map.carve_veins(
                veins,
                rng,
                |rng| {
                    Pos::new(
                        rng.range_i32(0, sx),
                        rng.range_i32(0, sy),
                        rng.range_i32(0, surface_z),
                    )
                },
                |map, next| map.contains(next) && next.z < surface_z,
            );
        }
        map.reveal_from_sky();
        map
    }

    /// Winding ore veins: each starts at `start` and wanders into tiles
    /// `inside` allows.
    fn carve_veins(
        &mut self,
        veins: i32,
        rng: &mut Rng,
        start: impl Fn(&mut Rng) -> Pos,
        inside: impl Fn(&Map, Pos) -> bool,
    ) {
        for _ in 0..veins {
            let p = start(rng);
            let length = rng.range_i32(VEIN_LENGTH.0, VEIN_LENGTH.1);
            self.carve_vein(p, material::ORE, length, rng, &inside);
        }
    }

    /// One winding vein of `m`, `length` steps from `p` into tiles `inside`
    /// allows.
    pub(crate) fn carve_vein(
        &mut self,
        mut p: Pos,
        m: MaterialId,
        length: i32,
        rng: &mut Rng,
        inside: impl Fn(&Map, Pos) -> bool,
    ) {
        for _ in 0..length {
            self.set(p, Tile::new(m, Shape::Wall));
            let (dx, dy, dz) = VEIN_STEPS[rng.range_i32(0, VEIN_STEPS.len() as i32) as usize];
            let next = p.offset(dx, dy, dz);
            if inside(self, next) {
                p = next;
            }
        }
    }

    /// Reveals what can be seen from the top level down.
    pub(crate) fn reveal_from_sky(&mut self) {
        let (sx, sy, sz) = self.size();
        let sky: Vec<Pos> = (0..sy)
            .flat_map(|y| (0..sx).map(move |x| Pos::new(x, y, sz - 1)))
            .collect();
        self.reveal_from(sky);
    }

    /// The highest tile in a column that is not open air, if it can be
    /// walked on.
    pub fn top(&self, x: i32, y: i32) -> Option<Pos> {
        let (_, _, sz) = self.size();
        let top = (0..sz)
            .rev()
            .map(|z| Pos::new(x, y, z))
            .find(|&p| self.get(p).is_some_and(|t| t.shape() != Shape::Open))?;
        self.walkable(top).then_some(top)
    }

    /// The cavern layer (0 the shallowest) of the open space at `p`: the
    /// first tile at or under it, through open air, that is a cavern floor
    /// within [`CAVERN_HEADROOM`](crate::CAVERN_HEADROOM) levels. Solid
    /// rock and the rest of the map are in none.
    pub fn cavern_of(&self, p: Pos) -> Option<usize> {
        for down in 0..=crate::CAVERN_HEADROOM {
            let t = self.get(p.offset(0, 0, -down))?;
            if let Some(layer) = material::cavern_layer(t.material()) {
                return Some(layer);
            }
            if t.shape() != Shape::Open {
                return None;
            }
        }
        None
    }

    /// Reveals each start tile, then floods through the open space that can
    /// be seen from it: horizontally through anything that is not a wall,
    /// and vertically through open space and stairs. Walls bordering that
    /// space are revealed but stop the flood. Already revealed open space
    /// stops it too, since its borders were revealed when it was.
    pub fn reveal_from(&mut self, starts: impl IntoIterator<Item = Pos>) {
        let mut stack = Vec::new();
        for p in starts {
            if let Some(t) = self.get(p) {
                self.set(p, t.with_revealed(true));
                stack.push(p);
            }
        }
        while let Some(p) = stack.pop() {
            let tile = self.get(p).expect("only map tiles are pushed");
            if tile.shape() == Shape::Wall {
                continue;
            }
            let mut look = |map: &mut Map, n: Pos| {
                if let Some(t) = map.get(n)
                    && !t.revealed()
                {
                    map.set(n, t.with_revealed(true));
                    if t.shape() != Shape::Wall {
                        stack.push(n);
                    }
                }
            };
            for (dx, dy) in AROUND {
                look(self, p.offset(dx, dy, 0));
            }
            if tile.see_through_down() {
                look(self, p.down());
            }
            if self.get(p.up()).is_some_and(Tile::see_through_down) {
                look(self, p.up());
            }
        }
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
    fn cavern_of_names_the_layer_of_the_open_space_over_a_cavern_floor() {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        let open = Tile::new(material::AIR, Shape::Open);
        map.set(
            Pos::new(1, 1, 5),
            Tile::new(material::CAVERN_MIDDLE, Shape::Floor),
        );
        for z in 6..=7 {
            map.set(Pos::new(1, 1, z), open);
        }
        map.set(Pos::new(1, 1, 8), open);
        assert_eq!(map.cavern_of(Pos::new(1, 1, 5)), Some(1));
        assert_eq!(map.cavern_of(Pos::new(1, 1, 6)), Some(1));
        assert_eq!(map.cavern_of(Pos::new(1, 1, 7)), Some(1));
        assert_eq!(map.cavern_of(Pos::new(1, 1, 8)), None);
        assert_eq!(map.cavern_of(Pos::new(1, 1, 4)), None);
        assert_eq!(map.cavern_of(Pos::new(2, 2, 6)), None);
        assert_eq!(map.cavern_of(Pos::new(1, 1, 99)), None);
        map.set(Pos::new(1, 1, 6), Tile::new(material::STONE, Shape::Wall));
        assert_eq!(map.cavern_of(Pos::new(1, 1, 7)), None);
        map.set(
            Pos::new(3, 3, 0),
            Tile::new(material::CAVERN_UPPER, Shape::Floor),
        );
        map.set(
            Pos::new(4, 3, 0),
            Tile::new(material::CAVERN_LOWER, Shape::Floor),
        );
        assert_eq!(map.cavern_of(Pos::new(3, 3, 0)), Some(0));
        assert_eq!(map.cavern_of(Pos::new(4, 3, 0)), Some(2));
    }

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
        let ore = map
            .tiles()
            .iter()
            .filter(|t| t.material() == material::ORE)
            .count();
        assert!(ore > 0);
    }

    #[test]
    fn only_the_sky_and_surface_start_revealed() {
        let map = Map::layered(1, 1, 1, 10, &mut Rng::new(7));
        let revealed = |z| map.get(Pos::new(3, 3, z)).unwrap().revealed();
        assert!(revealed(15) && revealed(11) && revealed(10));
        assert!(!revealed(9) && !revealed(0));
    }

    #[test]
    fn opening_a_tile_reveals_its_walls_and_any_cave_behind_them() {
        let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
        let floor =
            |map: &mut Map, x| map.set(Pos::new(x, 5, 5), Tile::new(material::STONE, Shape::Floor));
        floor(&mut map, 3);
        for x in 5..8 {
            floor(&mut map, x);
        }
        map.reveal_from([Pos::new(3, 5, 5)]);
        let revealed = |map: &Map, x| map.get(Pos::new(x, 5, 5)).unwrap().revealed();
        assert!(revealed(&map, 2) && revealed(&map, 4));
        assert!(!revealed(&map, 5) && !revealed(&map, 7));
        assert!(!map.get(Pos::new(3, 5, 4)).unwrap().revealed());

        map.set(Pos::new(4, 5, 5), Tile::new(material::STONE, Shape::Floor));
        map.reveal_from([Pos::new(4, 5, 5)]);
        assert!(revealed(&map, 7) && revealed(&map, 8));
        assert!(!revealed(&map, 9));
    }
}
