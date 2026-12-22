//! Draws the app icon: the game's own gold ring sprite (the `Ring` item art,
//! 8 dots a side) on a dark rounded square, the same every run.
//!
//! `icon [FILE]` writes a 512x512 PNG, `assets/icon.png` by default. This
//! is a placeholder picture, drawn by code until there is real art.

const SIZE: usize = 512;
const DOT: usize = 48;
const MARGIN: usize = (SIZE - 8 * DOT) / 2;
/// Square's gap to the canvas edge and its corner radius, in pixels.
const INSET: f32 = 24.0;
const RADIUS: f32 = 100.0;
const BACKDROP: [u8; 3] = [24, 22, 32];
/// The ring rows of the `Ring` sprite in `render/item_art.rs`, without
/// its empty border: `k` outline, `l`, `m` and `d` light, mid and dark gold.
const RING: [&str; 8] = [
    "..kkkk..", ".kmllmk.", "kml..lmk", "km....mk", "km....mk", "kmd..dmk", ".kmddmk.", "..kkkk..",
];

fn gold(letter: u8) -> Option<[u8; 3]> {
    match letter {
        b'k' => Some([60, 40, 10]),
        b'l' => Some([245, 215, 120]),
        b'm' => Some([214, 170, 50]),
        b'd' => Some([150, 110, 30]),
        _ => None,
    }
}

/// How much of the pixel the rounded square covers, in 16 samples.
fn coverage(x: usize, y: usize) -> u32 {
    let (lo, hi) = (INSET, SIZE as f32 - INSET);
    let mut hits = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            let px = x as f32 + (sx as f32 + 0.5) / 4.0;
            let py = y as f32 + (sy as f32 + 0.5) / 4.0;
            let dx = (lo + RADIUS - px).max(px - (hi - RADIUS)).max(0.0);
            let dy = (lo + RADIUS - py).max(py - (hi - RADIUS)).max(0.0);
            let inside = px >= lo && px <= hi && py >= lo && py <= hi;
            if inside && dx * dx + dy * dy <= RADIUS * RADIUS {
                hits += 1;
            }
        }
    }
    hits
}

fn render() -> Vec<u8> {
    let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let ring = (x >= MARGIN && y >= MARGIN)
                .then(|| {
                    let (col, row) = ((x - MARGIN) / DOT, (y - MARGIN) / DOT);
                    RING.get(row).and_then(|r| gold(*r.as_bytes().get(col)?))
                })
                .flatten();
            let rgb = ring.unwrap_or(BACKDROP);
            let alpha = (coverage(x, y) * 255 / 16) as u8;
            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    rgba
}

fn encode() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, SIZE as u32, SIZE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer.write_image_data(&render()).expect("png data");
    writer.finish().expect("png end");
    out
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or("assets/icon.png".into());
    std::fs::write(&path, encode()).expect("write icon");
    println!("wrote {path}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_icon_is_what_the_tool_draws() {
        let committed = include_bytes!("../../../../assets/icon.png");
        assert!(
            committed.as_slice() == encode(),
            "assets/icon.png is stale: run `cargo run -p tools --bin icon`"
        );
    }

    #[test]
    fn ring_sits_in_the_middle_and_corners_are_clear() {
        let rgba = render();
        let at = |x: usize, y: usize| &rgba[(y * SIZE + x) * 4..][..4];
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(SIZE - 1, SIZE - 1)[3], 0);
        assert_eq!(at(SIZE / 2, SIZE / 2), [24, 22, 32, 255]);
        assert_eq!(
            at(MARGIN + 2 * DOT + 10, MARGIN + DOT + 10),
            [214, 170, 50, 255]
        );
    }
}
