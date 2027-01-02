//! The boxes and barrels that stand in the stores: open, so what is inside
//! and how much of it shows from every view.

use super::shapes::{Kit, Part, Span, Stuff, Thing};
use sim::{ItemKind, MaterialId, Pos, StoreBin, Stored, World, material, tile_holds};

/// How full the fullest looks.
pub const FULL: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Held {
    Goods(MaterialId),
    Item(ItemKind, MaterialId),
}

/// A box or barrel in a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BinLook {
    pub bin: StoreBin,
    pub held: Option<Held>,
    /// From 0 for empty to [`FULL`].
    pub fill: u8,
}

impl BinLook {
    pub fn empty(bin: StoreBin) -> BinLook {
        BinLook {
            bin,
            held: None,
            fill: 0,
        }
    }

    /// The one standing on the stockpile tile `p`.
    pub fn at(world: &World, p: Pos, bin: StoreBin) -> BinLook {
        let pile = world.piles().get(&p).filter(|pile| pile.amount > 0);
        let (held, count, what) = if let Some(pile) = pile {
            let m = pile.material;
            // Every stamp looks the same.
            let shown = if material::is_coins(m) {
                material::class(m)
            } else {
                m
            };
            (Held::Goods(shown), pile.amount.into(), Stored::Goods(m))
        } else {
            let ids = world.items_at(p);
            let Some(item) = ids.first().and_then(|&id| world.items().get(id)) else {
                return BinLook::empty(bin);
            };
            let held = Held::Item(item.kind, super::looks_made_of(world, item));
            (held, ids.len(), Stored::Item(item.kind))
        };
        let whole = tile_holds(Some(bin), what).max(1);
        BinLook {
            bin,
            held: Some(held),
            fill: (count * usize::from(FULL)).div_ceil(whole).min(FULL.into()) as u8,
        }
    }

    pub fn part(self) -> Part {
        Part {
            whole: Thing::Bin(self),
            x: 0,
            y: 0,
            facing: 0,
            gem: None,
        }
    }

    pub(super) fn build(self, k: &mut Kit) {
        match self.bin {
            StoreBin::Box => open_box(k),
            StoreBin::Barrel => open_barrel(k),
        }
        self.gauge(k);
        if self.fill == 0 {
            return;
        }
        match (self.bin, self.held) {
            (StoreBin::Box, Some(Held::Goods(m))) => boxed_goods(k, m, self.fill),
            (StoreBin::Box, Some(Held::Item(kind, m))) => boxed_items(k, kind, m, self.fill),
            (StoreBin::Barrel, Some(Held::Goods(m) | Held::Item(_, m))) => {
                barrelled(k, m, self.fill);
            }
            (_, None) => {}
        }
    }

    /// A slot in each side with what is inside behind it, up to where it
    /// reaches: nobody of a citizen's height looks down into a barrel.
    fn gauge(self, k: &mut Kit) {
        let (west, east, north, south, low, high) = match self.bin {
            StoreBin::Box => (WEST, EAST, NORTH, SOUTH, 2.0, 11.5),
            StoreBin::Barrel => (MIDDLE - R, MIDDLE + R, MIDDLE - R, MIDDLE + R, 5.0, 17.0),
        };
        let (x, y) = ((west + east) / 2.0, (north + south) / 2.0);
        let of = self.held.map(|h| match h {
            Held::Goods(m) | Held::Item(_, m) => m,
        });
        let level = low + 0.8 + (high - low - 1.6) * f32::from(self.fill) / f32::from(FULL);
        let mut side = |wide: f32, out: f32, stuff, h| {
            let of = of.filter(|_| stuff == Stuff::Load);
            k.cube(stuff, about(x, wide), (south, south + out), h)
                .of(of);
            k.cube(stuff, about(x, wide), (north - out, north), h)
                .of(of);
            k.cube(stuff, (west - out, west), about(y, wide), h).of(of);
            k.cube(stuff, (east, east + out), about(y, wide), h).of(of);
        };
        side(2.2, 0.5, Stuff::Leather, (low, high));
        side(1.5, 0.7, Stuff::Hollow, (low + 0.8, high - 0.8));
        if self.fill > 0 {
            side(1.5, 0.9, Stuff::Load, (low + 0.8, level));
        }
    }
}

/// The inside of a box: across, down and its floor.
const X: (f32, f32) = (5.5, 26.5);
const Y: (f32, f32) = (8.0, 24.5);
const FLOOR: f32 = 1.5;
/// Its outsides.
const WEST: f32 = 4.0;
const EAST: f32 = 28.0;
const NORTH: f32 = 6.5;
const SOUTH: f32 = 26.0;
const BRIM: f32 = 13.0;

fn open_box(k: &mut Kit) {
    let (west, east, north, south) = (WEST, EAST, NORTH, SOUTH);
    k.cube(Stuff::DarkWood, X, Y, (0.0, FLOOR))
        .cube(Stuff::Wood, (west, east), (north, Y.0), (0.0, BRIM))
        .cube(Stuff::Wood, (west, east), (Y.1, south), (0.0, BRIM))
        .cube(Stuff::Wood, (west, X.0), Y, (0.0, BRIM))
        .cube(Stuff::Wood, (X.1, east), Y, (0.0, BRIM));
    for x in [(west - 0.6, west + 2.4), (east - 2.4, east + 0.6)] {
        for y in [(north - 0.6, north + 2.0), (south - 2.0, south + 0.6)] {
            k.cube(Stuff::DarkWood, x, y, (0.0, BRIM + 1.0));
        }
    }
}

fn open_barrel(k: &mut Kit) {
    let h = (0.0, 19.0);
    for (from, to, inner, outer) in [
        (-R, -0.84 * R, 0.0, 0.66 * R),
        (-0.84 * R, -0.48 * R, NARROW, 0.88 * R),
        (-0.48 * R, 0.48 * R, WIDE, R),
        (0.48 * R, 0.84 * R, NARROW, 0.88 * R),
        (0.84 * R, R, 0.0, 0.66 * R),
    ] {
        for (a, b) in [(-outer, -inner), (inner, outer)] {
            let x = (MIDDLE + a, MIDDLE + b);
            k.curved(Stuff::Staves, x, (MIDDLE + from, MIDDLE + to), h);
        }
    }
    filling(k, Stuff::DarkWood, None, 1.5);
}

const MIDDLE: f32 = 16.0;
const R: f32 = 10.5;
/// Half of what is hollow in the barrel, across its ends and its middle.
const NARROW: f32 = 0.64 * R;
const WIDE: f32 = R - 1.6;

/// Fills the barrel up to `h`.
fn filling(k: &mut Kit, stuff: Stuff, of: Option<MaterialId>, h: f32) {
    for (x, y) in [(WIDE, 0.48 * R), (NARROW, 0.84 * R)] {
        let (x, y) = ((MIDDLE - x, MIDDLE + x), (MIDDLE - y, MIDDLE + y));
        k.curved(stuff, x, y, (0.2, h));
        k.of(of);
    }
}

fn barrelled(k: &mut Kit, m: MaterialId, fill: u8) {
    let level = [0.0, 6.0, 10.0, 14.0, 17.8][usize::from(fill)];
    let wet = matches!(
        m,
        material::DRINK | material::BREW | material::MILK | material::WATER
    );
    if wet {
        filling(k, Stuff::Wet, Some(m), level);
        return;
    }
    filling(k, Stuff::Load, Some(m), level);
    // Heaped, a little different in each.
    for (i, (x, y, r)) in [
        (-5.4, -1.0, 2.6),
        (-1.2, -5.0, 2.4),
        (0.4, 0.2, 3.0),
        (4.8, -2.2, 2.4),
        (3.8, 3.6, 2.2),
        (-3.2, 4.4, 2.4),
    ]
    .into_iter()
    .enumerate()
    {
        let up = 1.0 + (i * 7 % 4) as f32 * 0.6;
        let (x, y) = (MIDDLE + x, MIDDLE + y);
        k.cube(
            Stuff::Load,
            (x - r, x + r),
            (y - r, y + r),
            (level, level + up),
        )
        .of(Some(m));
    }
}

/// How goods lie in a box.
enum Lie {
    /// Standing on end.
    Logs,
    /// Squared pieces or folded cloth, in layers.
    Stacked,
    /// Round, in columns of their own height.
    Coins,
    /// On end, a knob at the top.
    Bones,
    /// Small figures side by side.
    Carvings,
    /// Cut stones, each with its own facets.
    Gems,
    /// Powder in one smooth mound.
    Ash,
    Heaped,
}

fn lie(m: MaterialId) -> Lie {
    let class = material::class(m);
    let stacked = matches!(
        m,
        material::BLOCK
            | material::METAL
            | material::CLOTH
            | material::LEATHER
            | material::HIDE
            | material::PAPER
            | material::PARCHMENT
            | material::BINDING
    );
    if class == material::WOOD {
        Lie::Logs
    } else if material::is_coins(m) {
        Lie::Coins
    } else if material::cut_gem(m).is_some() {
        Lie::Gems
    } else if material::ash_kind(m).is_some() {
        Lie::Ash
    } else if [material::BONE_CARVING, material::BEAST_CARVING].contains(&class) {
        Lie::Carvings
    } else if super::bone_art::is_bony(m) {
        Lie::Bones
    } else if stacked
        || class == material::PLANKS
        || material::is_bar(m)
        || material::block_stone(m).is_some()
    {
        Lie::Stacked
    } else {
        Lie::Heaped
    }
}

fn boxed_goods(k: &mut Kit, m: MaterialId, fill: u8) {
    let (wide, deep) = (X.1 - X.0, Y.1 - Y.0);
    let load = Some(m);
    let level = [0.0, 5.0, 7.0, 9.5, 12.5][usize::from(fill)];
    let cover = cover(fill);
    if matches!(lie(m), Lie::Stacked | Lie::Heaped | Lie::Ash) {
        k.cube(Stuff::Load, cover, Y, (FLOOR, level)).of(load);
    }
    match lie(m) {
        Lie::Logs => {
            // On end, as the sawn ends are what tells logs from the box.
            for (i, at) in places(12, 4, 3).enumerate() {
                if at.0 > cover.1 {
                    continue;
                }
                let top = level + 1.5 + (i * 5 % 3) as f32 * 1.5;
                k.drum(Stuff::Pole, at, 2.6, (0.2, top));
                k.of_last(5, load);
            }
        }
        Lie::Coins => {
            for (i, at) in places(20, 5, 4).enumerate() {
                if at.0 > cover.1 {
                    continue;
                }
                let top = level + (i * 7 % 4) as f32 * 1.2;
                k.drum(Stuff::Load, at, 1.8, (FLOOR, top));
                k.of_last(5, load);
            }
        }
        Lie::Bones => {
            for (i, (x, y)) in places(15, 5, 3).enumerate() {
                if x > cover.1 {
                    continue;
                }
                let top = level + 1.0 + (i * 7 % 4) as f32 * 1.4;
                let (west, east) = ((x - 1.7, x - 0.2), (x + 0.2, x + 1.7));
                k.cube(Stuff::Load, about(x, 0.8), about(y, 0.8), (FLOOR, top))
                    .cube(Stuff::Load, west, about(y, 1.1), (top, top + 1.8))
                    .cube(Stuff::Load, east, about(y, 1.1), (top, top + 1.8))
                    .of_last(3, load);
            }
        }
        Lie::Carvings => {
            for (x, y) in places(12, 4, 3) {
                if x > cover.1 {
                    continue;
                }
                k.cube(Stuff::Load, about(x, 1.9), about(y, 1.2), (FLOOR, level))
                    .cube(
                        Stuff::Load,
                        (x - 1.9, x - 0.3),
                        about(y, 1.0),
                        (level, level + 2.6),
                    )
                    .of_last(2, load);
            }
        }
        Lie::Gems => {
            k.cube(Stuff::Soot, cover, Y, (FLOOR, level - 1.0));
            for (i, (x, y)) in places(20, 5, 4).enumerate() {
                if x > cover.1 {
                    continue;
                }
                let up = level + (i * 7 % 4) as f32 * 0.8;
                let (x, y) = (x + (i / 5 % 2) as f32 * 0.5, y + (i % 2) as f32 * 0.5);
                k.cube(Stuff::Gem, about(x, 1.7), about(y, 1.2), (FLOOR, up))
                    .cube(Stuff::Gem, about(x, 0.9), about(y, 0.7), (up, up + 1.0))
                    .of_last(2, load);
            }
        }
        Lie::Ash => {
            let (west, east) = cover;
            for i in 1..5 {
                let (x, y) = (i as f32 * (east - west) / 10.0, i as f32 * deep / 10.0);
                let low = level + (i - 1) as f32 * 0.8;
                k.cube(
                    Stuff::Load,
                    (west + x, east - x),
                    (Y.0 + y, Y.1 - y),
                    (low, low + 0.8),
                )
                .of(load);
            }
        }
        Lie::Stacked => {
            let (across, down) = (3, 2);
            for i in 0..across * down {
                let (a, b) = (wide / across as f32, deep / down as f32);
                let x = X.0 + a * (i % across) as f32;
                let y = Y.1 - b * (i / across + 1) as f32;
                let up = level + 2.4 + (i * 5 % 3) as f32 * 0.5;
                if x > cover.1 - 1.0 {
                    continue;
                }
                let x = (x + 0.5, x + a - 0.5);
                k.cube(Stuff::Load, x, (y + 0.6, y + b - 0.6), (level, up))
                    .of(load);
            }
        }
        Lie::Heaped => {
            let (across, down) = (3, 3);
            for i in 0..across * down {
                let (a, b) = (wide / across as f32, deep / down as f32);
                let shift = (i * 7 % 3) as f32 * 0.6;
                let x = X.0 + a * (i % across) as f32 + shift;
                if x > cover.1 - 1.0 {
                    continue;
                }
                let y = Y.1 - b * (i / across + 1) as f32;
                let up = level + 1.6 + (i * 5 % 4) as f32 * 1.1;
                let x = (x, (x + a - 1.5).min(X.1));
                k.cube(Stuff::Load, x, (y + shift, y + b - 1.0), (level, up))
                    .of(load);
            }
        }
    }
}

/// How much of a box's floor is covered, from the west; from three quarters
/// on all of it, only higher.
fn cover(fill: u8) -> Span {
    let part = (f32::from(fill) / 3.0).min(1.0);
    (X.0, X.0 + (X.1 - X.0) * part)
}

/// The middles of `n` even places in a box, `across` to a row, from the
/// front.
fn places(n: usize, across: usize, down: usize) -> impl Iterator<Item = (f32, f32)> {
    let (a, b) = ((X.1 - X.0) / across as f32, (Y.1 - Y.0) / down as f32);
    (0..n.min(across * down)).map(move |i| {
        let (x, y) = (i % across, i / across);
        (X.0 + a * (x as f32 + 0.5), Y.1 - b * (y as f32 + 0.5))
    })
}

fn about(at: f32, half: f32) -> (f32, f32) {
    (at - half, at + half)
}

fn boxed_items(k: &mut Kit, kind: ItemKind, m: MaterialId, fill: u8) {
    let n = usize::from(fill);
    let load = Some(m);
    match kind {
        ItemKind::Sword => {
            for (x, y) in places(2 * n, 4, 2) {
                k.cube(Stuff::Load, about(x, 1.2), about(y, 0.5), (FLOOR, 14.5))
                    .of(load)
                    .cube(Stuff::Brass, about(x, 2.6), about(y, 0.9), (14.5, 16.0))
                    .cube(Stuff::Leather, about(x, 0.8), about(y, 0.8), (16.0, 20.5))
                    .cube(Stuff::Brass, about(x, 1.2), about(y, 1.2), (20.5, 22.0));
            }
        }
        ItemKind::Spear => {
            for (x, y) in places(2 * n, 4, 2) {
                k.cube(Stuff::Lumber, about(x, 0.7), about(y, 0.7), (FLOOR, 23.0))
                    .cube(Stuff::Load, about(x, 1.7), about(y, 0.7), (22.0, 26.0))
                    .of(load)
                    .cube(Stuff::Load, about(x, 0.8), about(y, 0.6), (26.0, 29.0))
                    .of(load);
            }
        }
        ItemKind::Arrow | ItemKind::Bolt => {
            let (top, flight) = if kind == ItemKind::Arrow {
                (20.0, Stuff::Foam)
            } else {
                (16.0, Stuff::Red)
            };
            for (i, (x, y)) in places(3 * n, 4, 3).enumerate() {
                let top = top + (i * 5 % 3) as f32;
                k.cube(Stuff::Lumber, about(x, 0.6), about(y, 0.6), (FLOOR, top))
                    .cube(flight, about(x, 1.7), about(y, 0.4), (top - 4.5, top - 0.5))
                    .cube(flight, about(x, 0.4), about(y, 1.7), (top - 4.5, top - 0.5));
            }
        }
        ItemKind::Bow => {
            for (x, y) in places(n, 4, 1) {
                k.cube(Stuff::Load, about(x, 0.9), (y - 3.5, y - 1.5), (FLOOR, 9.0))
                    .of(load)
                    .cube(Stuff::Load, about(x, 0.9), (y - 5.5, y - 3.5), (8.0, 20.0))
                    .of(load)
                    .cube(Stuff::Load, about(x, 0.9), (y - 3.5, y - 1.5), (19.0, 24.0))
                    .of(load)
                    .cube(Stuff::Load, about(x, 0.9), (y - 1.5, y + 1.0), (23.0, 26.0))
                    .of(load)
                    .cube(Stuff::Foam, about(x, 0.3), (y, y + 0.6), (FLOOR, 24.0));
            }
        }
        ItemKind::Pick | ItemKind::Axe | ItemKind::Hammer => {
            for (i, (x, y)) in places(2 * n, 4, 2).enumerate() {
                let top = 18.0 + (i % 2) as f32 * 2.5;
                k.cube(Stuff::Lumber, about(x, 0.8), about(y, 0.8), (FLOOR, top));
                match kind {
                    ItemKind::Pick => k
                        .cube(
                            Stuff::Load,
                            about(x, 0.9),
                            about(y, 4.2),
                            (top - 2.4, top - 0.6),
                        )
                        .of(load),
                    ItemKind::Axe => k
                        .cube(
                            Stuff::Load,
                            about(x, 0.7),
                            (y, y + 4.4),
                            (top - 5.4, top - 0.4),
                        )
                        .of(load),
                    _ => k
                        .cube(
                            Stuff::Load,
                            about(x, 1.7),
                            about(y, 3.2),
                            (top - 3.2, top + 0.6),
                        )
                        .of(load),
                };
            }
        }
        ItemKind::Shield => {
            for (x, _) in places(n, 4, 1) {
                k.wheel_x(Stuff::Load, (16.2, 9.5), 7.6, about(x, 0.9));
                k.of_last(5, load);
                k.cube(Stuff::Brass, (x + 0.9, x + 2.0), (14.6, 17.8), (8.0, 11.0));
            }
        }
        ItemKind::Helm => {
            let under = [0.0, 3.5, 5.0, 7.0, 9.0][n];
            k.cube(Stuff::Load, cover(fill), Y, (FLOOR, FLOOR + under))
                .of(load);
            for (x, y) in places(6, 3, 2).filter(|&(x, _)| x < cover(fill).1) {
                let h = FLOOR + under;
                k.drum(Stuff::Load, (x, y), 3.2, (h, h + 4.4));
                k.of_last(5, load);
                k.cube(
                    Stuff::Load,
                    about(x, 1.9),
                    about(y, 1.9),
                    (h + 4.4, h + 5.8),
                )
                .of(load)
                .cube(
                    Stuff::Soot,
                    about(x, 2.2),
                    (y + 3.1, y + 3.4),
                    (h + 1.6, h + 2.8),
                );
            }
        }
        ItemKind::Mail | ItemKind::Greaves | ItemKind::Clothes | ItemKind::WinterClothes => {
            let each = [0.0, 7.0, 8.0, 10.5, 14.0][n];
            for (i, (x, y)) in places(4, 2, 2).enumerate() {
                if x > cover(fill.max(2)).1 || (n == 1 && i != 0) {
                    continue;
                }
                let top = FLOOR + each - (i * 3 % 4) as f32 * 0.5;
                k.cube(Stuff::Load, about(x, 4.8), about(y, 3.7), (FLOOR, top))
                    .of(load);
                match kind {
                    // A collar, two leg plates, a belt over the fold.
                    ItemKind::Mail => {
                        k.cube(
                            Stuff::Soot,
                            about(x, 2.2),
                            (y + 0.4, y + 2.6),
                            (top, top + 0.4),
                        );
                    }
                    ItemKind::Greaves => {
                        for x in [x - 2.3, x + 2.3] {
                            k.cube(Stuff::Load, about(x, 1.5), about(y, 3.4), (top, top + 1.8))
                                .of(load);
                        }
                    }
                    // Rolled fur on a thicker fold.
                    ItemKind::WinterClothes => {
                        k.cube(
                            Stuff::Fat,
                            about(x, 4.4),
                            (y + 0.6, y + 3.2),
                            (top, top + 1.6),
                        );
                    }
                    _ => {
                        k.cube(
                            Stuff::Leather,
                            about(x, 1.0),
                            about(y, 3.9),
                            (FLOOR, top + 0.5),
                        );
                    }
                }
            }
        }
        ItemKind::Book => {
            let wide = (X.1 - X.0) * [0.0, 0.5, 1.0, 0.5, 1.0][n];
            let back = n > 2;
            if back {
                k.cube(Stuff::Books, X, (Y.0 + 0.4, 15.6), (FLOOR, 13.5));
            }
            k.cube(Stuff::Books, (X.0, X.0 + wide), (16.6, 24.1), (FLOOR, 12.5));
            if m == super::WET_BOOK {
                k.cube(Stuff::Wet, (X.0, X.0 + wide), (16.6, 24.1), (12.5, 12.9));
            }
        }
        ItemKind::Drum => {
            for (i, (x, y)) in places([0, 1, 3, 4, 6][n], 3, 2).enumerate() {
                let top = 11.0 + (i % 2) as f32 * 2.0 + n as f32;
                k.drum(Stuff::Red, (x, y), 3.3, (FLOOR, top)).drum(
                    Stuff::Foam,
                    (x, y),
                    2.9,
                    (top, top + 0.6),
                );
            }
        }
        ItemKind::Pipe => {
            for (i, (x, y)) in places(2 * n, 4, 2).enumerate() {
                let top = 16.0 + (i * 5 % 4) as f32 * 1.5;
                k.cube(Stuff::Load, about(x, 0.9), about(y, 0.9), (FLOOR, top))
                    .of(load)
                    .cube(Stuff::Brass, about(x, 1.6), about(y, 1.6), (top, top + 1.4))
                    .cube(
                        Stuff::Soot,
                        about(x, 0.7),
                        about(y, 0.7),
                        (top + 1.4, top + 1.6),
                    );
            }
        }
        ItemKind::Ring
        | ItemKind::MagicRing
        | ItemKind::Amulet
        | ItemKind::PlainRing
        | ItemKind::PlainAmulet => {
            let magic = !matches!(kind, ItemKind::PlainRing | ItemKind::PlainAmulet);
            let metal = if magic { Stuff::Brass } else { Stuff::Load };
            // On a cloth near the brim, or nobody would see them.
            k.cube(Stuff::Red, X, Y, (FLOOR, 9.0));
            for (x, y) in places(3 * n, 4, 3) {
                let h = (9.0, 10.2);
                if matches!(kind, ItemKind::Amulet | ItemKind::PlainAmulet) {
                    k.cube(metal, about(x, 1.8), (y - 2.2, y - 1.6), h)
                        .cube(metal, (x - 1.8, x - 1.2), (y - 1.6, y + 0.4), h)
                        .cube(metal, (x + 1.2, x + 1.8), (y - 1.6, y + 0.4), h)
                        .cube(Stuff::Load, about(x, 1.4), (y + 0.2, y + 2.4), (9.0, 11.0))
                        .of_last(4, load);
                    continue;
                }
                k.cube(metal, about(x, 1.8), (y - 1.8, y - 0.9), h)
                    .cube(metal, about(x, 1.8), (y + 0.9, y + 1.8), h)
                    .cube(metal, (x - 1.8, x - 0.9), about(y, 0.9), h)
                    .cube(metal, (x + 0.9, x + 1.8), about(y, 0.9), h)
                    .of_last(4, load);
                if kind == ItemKind::MagicRing {
                    k.cube(Stuff::Blue, about(x, 0.9), (y - 2.2, y - 0.8), (10.2, 11.4));
                }
            }
        }
        ItemKind::Crown => {
            k.cube(Stuff::Red, X, Y, (FLOOR, 8.0));
            for (x, y) in places([0, 1, 2, 4, 6][n], 3, 2) {
                let (r, t) = (3.0, 0.9);
                let (west, east) = ((x - r, x - r + t), (x + r - t, x + r));
                let (north, south) = ((y - r, y - r + t), (y + r - t, y + r));
                let h = (8.0, 11.0);
                k.cube(Stuff::Load, about(x, r), north, h)
                    .cube(Stuff::Load, about(x, r), south, h)
                    .cube(Stuff::Load, west, about(y, r - t), h)
                    .cube(Stuff::Load, east, about(y, r - t), h);
                for x in [west, about(x, 0.5), east] {
                    for y in [north, south] {
                        k.cube(Stuff::Load, x, y, (11.0, 13.0));
                    }
                }
                k.of_last(10, load);
            }
        }
        // Mechanisms, and whatever else is small enough.
        _ => {
            let under = [0.0, 4.0, 5.5, 7.5, 9.5][n];
            k.cube(Stuff::Load, cover(fill), Y, (FLOOR, FLOOR + under))
                .of(load);
            for (x, y) in places(6, 3, 2).filter(|&(x, _)| x < cover(fill).1) {
                let h = FLOOR + under;
                k.cube(Stuff::Load, about(x, 3.0), about(y, 1.6), (h, h + 2.4))
                    .of(load)
                    .cube(Stuff::Load, about(x, 1.6), about(y, 3.0), (h, h + 2.4))
                    .of(load)
                    .cube(
                        Stuff::Iron,
                        about(x, 0.9),
                        about(y, 0.9),
                        (h + 2.4, h + 4.0),
                    );
            }
        }
    }
}

#[cfg(test)]
#[path = "bins_tests.rs"]
pub(crate) mod tests;
