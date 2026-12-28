//! Pictures of the art for review: contact sheets as PNG and animations as
//! GIF, written by the ignored dump tests from the real `Art`.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

pub const GROUND: [u8; 3] = [92, 128, 70];

/// A canvas of RGB the size of the picture, filled with ground.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas {
            w,
            h,
            rgb: GROUND.iter().copied().cycle().take(w * h * 3).collect(),
        }
    }

    /// Draws a square RGBA image of `side` at `at`, `zoom` times as big,
    /// mirrored when `flip`.
    pub fn blit(&mut self, at: (usize, usize), src: &[u8], side: usize, zoom: usize, flip: bool) {
        for y in 0..side * zoom {
            for x in 0..side * zoom {
                let sx = if flip { side - 1 - x / zoom } else { x / zoom };
                let i = ((y / zoom) * side + sx) * 4;
                let a = u32::from(src[i + 3]);
                if at.0 + x >= self.w || at.1 + y >= self.h {
                    continue;
                }
                let o = ((at.1 + y) * self.w + at.0 + x) * 3;
                for c in 0..3 {
                    let v =
                        (u32::from(src[i + c]) * a + u32::from(self.rgb[o + c]) * (255 - a)) / 255;
                    self.rgb[o + c] = v as u8;
                }
            }
        }
    }

    pub fn save(&self, path: &Path) {
        let file = std::fs::File::create(path).unwrap();
        let mut enc =
            png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&self.rgb)
            .unwrap();
    }
}

fn lzw(indices: &[u8]) -> Vec<u8> {
    // Code size 8, clearing before the table can grow past 9 bits.
    let mut bits = Vec::new();
    let (mut acc, mut n) = (0u32, 0u32);
    let mut put = |code: u32, size: u32, out: &mut Vec<u8>| {
        acc |= code << n;
        n += size;
        while n >= 8 {
            out.push(acc as u8);
            acc >>= 8;
            n -= 8;
        }
    };
    put(256, 9, &mut bits);
    for (i, &p) in indices.iter().enumerate() {
        if i > 0 && i % 250 == 0 {
            put(256, 9, &mut bits);
        }
        put(u32::from(p), 9, &mut bits);
    }
    put(257, 9, &mut bits);
    if n > 0 {
        bits.push(acc as u8);
    }
    bits
}

/// An animated GIF of canvases the same size, `delay` hundredths of a
/// second a frame. More than 256 colours keep the commonest 255.
pub fn gif(path: &Path, frames: &[Canvas], delay: u16) {
    let (w, h) = (frames[0].w, frames[0].h);
    let mut count: HashMap<[u8; 3], usize> = HashMap::new();
    for f in frames {
        for p in f.rgb.as_chunks::<3>().0 {
            *count.entry(*p).or_default() += 1;
        }
    }
    let mut common: Vec<([u8; 3], usize)> = count.into_iter().collect();
    common.sort_by_key(|&(c, n)| (std::cmp::Reverse(n), c));
    let mut palette: Vec<[u8; 3]> = common.iter().take(255).map(|&(c, _)| c).collect();
    palette.push(GROUND);
    let mut nearest: HashMap<[u8; 3], u8> = HashMap::new();
    let mut index = |c: [u8; 3]| -> u8 {
        *nearest.entry(c).or_insert_with(|| {
            let dist = |q: &[u8; 3]| {
                (0..3)
                    .map(|k| (i32::from(q[k]) - i32::from(c[k])).pow(2))
                    .sum::<i32>()
            };
            let best = palette
                .iter()
                .enumerate()
                .min_by_key(|(_, q)| dist(q))
                .unwrap()
                .0;
            best as u8
        })
    };
    let indexed: Vec<Vec<u8>> = frames
        .iter()
        .map(|f| f.rgb.as_chunks::<3>().0.iter().map(|&p| index(p)).collect())
        .collect();
    let mut table = palette.clone();
    table.resize(256, [0; 3]);
    let mut b = Vec::new();
    b.extend(b"GIF89a");
    b.extend((w as u16).to_le_bytes());
    b.extend((h as u16).to_le_bytes());
    b.extend([0xF7, 0, 0]);
    for c in &table {
        b.extend(c);
    }
    b.extend([0x21, 0xFF, 0x0B]);
    b.extend(b"NETSCAPE2.0");
    b.extend([3, 1, 0, 0, 0]);
    for f in &indexed {
        b.extend([0x21, 0xF9, 4, 0]);
        b.extend(delay.to_le_bytes());
        b.extend([0, 0]);
        b.push(0x2C);
        b.extend([0, 0, 0, 0]);
        b.extend((w as u16).to_le_bytes());
        b.extend((h as u16).to_le_bytes());
        b.extend([0, 8]);
        for chunk in lzw(f).chunks(255) {
            b.push(chunk.len() as u8);
            b.extend(chunk);
        }
        b.push(0);
    }
    b.push(0x3B);
    std::fs::File::create(path).unwrap().write_all(&b).unwrap();
}

/// The pixels not joined (corners count) to the largest piece of a
/// square image of `side`.
pub fn loose(f: &[u8], side: usize) -> Vec<(usize, usize)> {
    let solid: Vec<bool> = f.as_chunks::<4>().0.iter().map(|p| p[3] != 0).collect();
    let mut piece = vec![usize::MAX; solid.len()];
    let mut sizes = Vec::new();
    for start in (0..solid.len()).filter(|&i| solid[i]) {
        if piece[start] != usize::MAX {
            continue;
        }
        let id = sizes.len();
        let mut size = 0;
        let mut stack = vec![start];
        piece[start] = id;
        while let Some(i) = stack.pop() {
            size += 1;
            let (x, y) = ((i % side) as i32, (i / side) as i32);
            for (dx, dy) in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let (nx, ny) = (x + dx, y + dy);
                if !(0..side as i32).contains(&nx) || !(0..side as i32).contains(&ny) {
                    continue;
                }
                let j = ny as usize * side + nx as usize;
                if solid[j] && piece[j] == usize::MAX {
                    piece[j] = id;
                    stack.push(j);
                }
            }
        }
        sizes.push(size);
    }
    let main = (0..sizes.len()).max_by_key(|&i| sizes[i]).unwrap();
    (0..solid.len())
        .filter(|&i| solid[i] && piece[i] != main)
        .map(|i| (i % side, i / side))
        .collect()
}
