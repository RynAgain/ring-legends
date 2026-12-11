//! Draws one z-level of the map into an RGBA pixel buffer. Pure code with
//! no Bevy types, so it is unit-tested directly.

use sim::{DigKind, Map, MaterialId, Pos, Shape, Tile, material};

/// Pixels per tile edge.
pub const TILE: i32 = 16;

pub type Rgb = [u8; 3];

const OPEN_DARK: Rgb = [18, 20, 28];
const GLYPH: Rgb = [235, 225, 195];

pub fn material_color(m: MaterialId) -> Rgb {
    match m {
        material::SOIL => [128, 92, 60],
        material::STONE => [126, 126, 134],
        material::ORE => [112, 104, 100],
        _ => [200, 0, 200],
    }
}

pub fn material_name(m: MaterialId) -> &'static str {
    match m {
        material::AIR => "air",
        material::SOIL => "soil",
        material::STONE => "stone",
        material::ORE => "ore",
        _ => "unknown",
    }
}

pub fn dig_color(kind: DigKind) -> Rgb {
    match kind {
        DigKind::Floor => [240, 200, 60],
        DigKind::Stair => [80, 200, 230],
        DigKind::Channel => [240, 130, 50],
        DigKind::Ramp => [110, 220, 110],
    }
}

fn scale(c: Rgb, f: f32) -> Rgb {
    c.map(|v| (f32::from(v) * f).clamp(0.0, 255.0) as u8)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t) as u8)
}

fn noise(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ (z as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^ (h >> 12)
}

fn is_stair_glyph(px: i32, py: i32) -> bool {
    (3..=12).contains(&px)
        && (3..=12).contains(&py)
        && ((px - py).abs() <= 0 || (px + py - 15).abs() <= 0)
}

fn is_ramp_glyph(px: i32, py: i32) -> bool {
    (4..=11).contains(&py)
        && (2 * px - 15).abs() <= 2 * (py - 4) + 1
        && (py == 11 || (2 * px - 15).abs() >= 2 * (py - 4) - 1)
}

/// Colour of pixel (`px`, `py`) inside a tile that is seen directly.
fn solid_pixel(tile: Tile, p: Pos, px: i32, py: i32) -> Rgb {
    let base = material_color(tile.material());
    let n = noise(p.x * TILE + px, p.y * TILE + py, p.z);
    let grain = 0.92 + (n % 17) as f32 / 100.0;
    match tile.shape() {
        Shape::Wall => {
            if tile.material() == material::ORE && n.is_multiple_of(11) {
                return [222, 182, 64];
            }
            let mortar = py % 8 == 0 || (px + if (py / 8) % 2 == 0 { 0 } else { 8 }) % 16 == 0;
            scale(base, if mortar { 0.72 } else { grain })
        }
        Shape::Floor => scale(base, 0.55 * grain),
        Shape::Stair => {
            if is_stair_glyph(px, py) {
                GLYPH
            } else {
                scale(base, 0.55 * grain)
            }
        }
        Shape::Ramp => {
            if is_ramp_glyph(px, py) {
                GLYPH
            } else {
                scale(base, 0.6 * grain)
            }
        }
        Shape::Open => OPEN_DARK,
    }
}

/// Colour of an open tile: a faded view of what is below it.
fn open_pixel(map: &Map, p: Pos, px: i32, py: i32) -> Rgb {
    match map.get(p.down()) {
        Some(below) if below.shape() == Shape::Wall => {
            let base = material_color(below.material());
            scale(base, 0.42)
        }
        Some(below) if below.shape() != Shape::Open => {
            mix(solid_pixel(below, p.down(), px, py), OPEN_DARK, 0.6)
        }
        _ => OPEN_DARK,
    }
}

/// Designations on level `z`, indexed by `y * width + x`.
pub fn designations(
    map: &Map,
    jobs: impl Iterator<Item = (Pos, DigKind)>,
    z: i32,
) -> Vec<Option<DigKind>> {
    let (sx, sy, _) = map.size();
    let mut out = vec![None; (sx * sy) as usize];
    for (p, kind) in jobs {
        if p.z == z {
            out[(p.y * sx + p.x) as usize] = Some(kind);
        }
    }
    out
}

/// Draws level `z` into `out`, which holds `width * TILE` by
/// `height * TILE` RGBA pixels, top row first.
pub fn draw_level(map: &Map, designated: &[Option<DigKind>], z: i32, out: &mut [u8]) {
    let (sx, sy, _) = map.size();
    let row = (sx * TILE) as usize;
    assert_eq!(out.len(), row * (sy * TILE) as usize * 4);
    for ty in 0..sy {
        for tx in 0..sx {
            let p = Pos::new(tx, ty, z);
            let tile = map.get(p).expect("inside the map");
            let mark = designated[(ty * sx + tx) as usize];
            for py in 0..TILE {
                for px in 0..TILE {
                    let mut c = if tile.shape() == Shape::Open {
                        open_pixel(map, p, px, py)
                    } else {
                        solid_pixel(tile, p, px, py)
                    };
                    if let Some(kind) = mark {
                        let edge = px == 0 || py == 0 || px == TILE - 1 || py == TILE - 1;
                        let dash = (px + py) % 6 < 3;
                        c = if edge && dash {
                            dig_color(kind)
                        } else {
                            mix(c, dig_color(kind), 0.3)
                        };
                    }
                    let i = ((ty * TILE + py) as usize * row + (tx * TILE + px) as usize) * 4;
                    out[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
        }
    }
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

    fn level(map: &Map, z: i32, marks: &[(Pos, DigKind)]) -> Vec<u8> {
        let (sx, sy, _) = map.size();
        let mut out = vec![0; (sx * TILE * sy * TILE * 4) as usize];
        let d = designations(map, marks.iter().copied(), z);
        draw_level(map, &d, z, &mut out);
        out
    }

    fn pixel(map: &Map, out: &[u8], x: i32, y: i32, px: i32, py: i32) -> Rgb {
        let row = (map.size().0 * TILE) as usize;
        let i = ((y * TILE + py) as usize * row + (x * TILE + px) as usize) * 4;
        [out[i], out[i + 1], out[i + 2]]
    }

    fn brightness(c: Rgb) -> u32 {
        c.iter().map(|&v| u32::from(v)).sum()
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
    fn walls_are_brighter_than_floors_and_open_ghosts_are_darker_still() {
        let map = Map::layered(1, 1, 1, 8, &mut Rng::new(1));
        let floor = level(&map, 8, &[]);
        let wall = level(&map, 7, &[]);
        let open = level(&map, 9, &[]);
        let f = brightness(pixel(&map, &floor, 4, 4, 5, 5));
        let w = brightness(pixel(&map, &wall, 4, 4, 5, 5));
        let o = brightness(pixel(&map, &open, 4, 4, 5, 5));
        assert!(w > f, "wall {w} floor {f}");
        assert!(f > o, "floor {f} open {o}");
    }

    #[test]
    fn designations_tint_their_tile_only() {
        let map = Map::layered(1, 1, 1, 8, &mut Rng::new(1));
        let p = Pos::new(3, 3, 7);
        let plain = level(&map, 7, &[]);
        let marked = level(&map, 7, &[(p, DigKind::Channel)]);
        assert_ne!(
            pixel(&map, &plain, 3, 3, 6, 6),
            pixel(&map, &marked, 3, 3, 6, 6)
        );
        assert_eq!(
            pixel(&map, &plain, 4, 3, 6, 6),
            pixel(&map, &marked, 4, 3, 6, 6)
        );
        assert_eq!(
            pixel(&map, &marked, 3, 3, 0, 0),
            dig_color(DigKind::Channel)
        );
    }

    #[test]
    fn glyphs_mark_stairs_and_ramps() {
        let mut map = Map::layered(1, 1, 1, 8, &mut Rng::new(1));
        map.set(Pos::new(2, 2, 8), Tile::new(material::SOIL, Shape::Stair));
        map.set(Pos::new(5, 2, 8), Tile::new(material::SOIL, Shape::Ramp));
        let out = level(&map, 8, &[]);
        assert_eq!(pixel(&map, &out, 2, 2, 3, 3), GLYPH);
        assert_eq!(pixel(&map, &out, 5, 2, 7, 4), GLYPH);
        assert_ne!(pixel(&map, &out, 6, 2, 3, 3), GLYPH);
    }
}
