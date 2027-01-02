//! Benches and engines as small solid shapes: each a list of boxes, drawn
//! from above for the fort view, from a corner in iso and as they are in
//! first person.

use super::bins::BinLook;
use super::pixel::{goods_color, noise, scale};
use super::{ItemLook, Rgb, wood};
use sim::{
    Furniture, ItemKind, Likeness, MaterialId, MechKind, Pos, StoreBin, WorkshopKind, material,
};

#[path = "statue_shapes.rs"]
mod statues;

/// Units along a tile's edge, one for each pixel of its art.
pub const UNIT: f32 = 32.0;
/// The highest a shape stands, under the cut at the next level.
#[cfg(test)]
const TALL: f32 = 30.0;

/// Across and up, what a door's leaf takes of its tile.
pub const LEAF: (Span, Span) = ((3.5, 28.5), (0.5, 27.0));

/// Something with a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Thing {
    Piece(Furniture),
    /// A mechanism, and whether it is thrown, shut or locked.
    Mech(MechKind, bool),
    /// A barrel put down somewhere.
    Barrel,
    /// A mound with a headstone.
    Grave,
    /// A coffin with someone in it.
    Coffin,
    /// A tile of a burial pit, and how far it is filled, by [`PIT_STAGES`].
    Pit(u8),
    /// A box or barrel in a store, or a box put down somewhere.
    Bin(BinLook),
    Statue(Likeness),
    /// A statue put down on its back.
    LaidStatue,
    /// A bench that works by magma, with none in reach.
    Cold(WorkshopKind),
}

/// How a burial pit looks: empty, some in it, half full and full.
pub const PIT_STAGES: u8 = 4;

/// One tile of a thing, which may stand on several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Part {
    pub whole: Thing,
    /// Tiles in from the west and north edge of the whole.
    pub x: u8,
    pub y: u8,
    /// 0 east, 1 west, 2 south, 3 north, for pieces that turn.
    pub facing: u8,
    /// The cut gem set in it.
    pub gem: Option<MaterialId>,
}

impl Part {
    /// Every tile of `whole` standing at `at`, and which part each holds.
    pub fn of(whole: Furniture, at: Pos) -> impl Iterator<Item = (Pos, Part)> {
        let tiles = whole.footprint(at);
        let west = tiles.iter().map(|p| p.x).min().unwrap_or(at.x);
        let north = tiles.iter().map(|p| p.y).min().unwrap_or(at.y);
        tiles.into_iter().map(move |p| {
            let (x, y) = ((p.x - west) as u8, (p.y - north) as u8);
            let facing = match whole {
                Furniture::Belt(facing) => facing,
                _ => 0,
            };
            (
                p,
                Part {
                    whole: Thing::Piece(whole),
                    x,
                    y,
                    facing,
                    gem: None,
                },
            )
        })
    }

    /// The boxes of the whole, `None` for a piece with no shape of its own.
    pub fn cubes(self) -> Option<Vec<Cube>> {
        let mut cubes = cubes(self.whole)?;
        if let (Some(gem), Some(at)) = (self.gem, gem_spot(self.whole)) {
            set_gem(&mut cubes, gem, at);
        }
        let (wide, deep) = size(self.whole);
        for c in &mut cubes {
            *c = match self.facing {
                1 => c.turned(2, (wide, deep)),
                2 => c.turned(1, (wide, deep)),
                3 => c.turned(3, (wide, deep)),
                _ => *c,
            };
        }
        Some(cubes)
    }

    /// A mechanism that stands up from the floor, `along` the way walls
    /// beside it run north to south. `None` for one that lies flat.
    pub fn mech(kind: MechKind, on: bool, along: bool) -> Option<Part> {
        let whole = Thing::Mech(kind, on);
        cubes(whole)?;
        let facing = if along { 2 } else { 0 };
        let (x, y) = (0, 0);
        Some(Part {
            whole,
            x,
            y,
            facing,
            gem: None,
        })
    }

    /// What an item put down looks like in the round; most are too small.
    pub fn item(item: ItemLook) -> Option<Part> {
        let whole = match item.kind {
            ItemKind::Barrel => Thing::Barrel,
            ItemKind::Box => Thing::Bin(BinLook::empty(StoreBin::Box)),
            ItemKind::Statue => Thing::LaidStatue,
            _ => return None,
        };
        let alone = item.below == [None; 2];
        alone.then_some(Part {
            whole,
            x: 0,
            y: 0,
            facing: 0,
            gem: item.gem,
        })
    }

    /// Where somebody lies, in a coffin or in the ground.
    pub fn grave(coffin: bool) -> Part {
        Part {
            whole: if coffin { Thing::Coffin } else { Thing::Grave },
            x: 0,
            y: 0,
            facing: 0,
            gem: None,
        }
    }

    /// A tile of a burial pit with `held` in it.
    pub fn pit(held: usize) -> Part {
        let stage = match held {
            0 => 0,
            n if n >= sim::PIT_HOLDS => PIT_STAGES - 1,
            n if n * 2 < sim::PIT_HOLDS => 1,
            _ => 2,
        };
        Part {
            whole: Thing::Pit(stage),
            ..Part::grave(false)
        }
    }

    pub fn statue(shows: Likeness) -> Part {
        Part {
            whole: Thing::Statue(shows),
            x: 0,
            y: 0,
            facing: 0,
            gem: None,
        }
    }

    /// A door's leaf without its frame.
    pub fn leaf(self) -> Vec<Cube> {
        let mut leaf = self.cubes().unwrap_or_default();
        leaf.retain(|c| c.stuff != Stuff::DarkWood);
        leaf
    }

    /// How high things put down on this tile lie.
    pub fn rest(self) -> f32 {
        let (x, y) = self.corner();
        let middle = |c: &Cube| {
            let over = |k: usize, at: f32| c.lo[k] < at + 20.0 && c.hi[k] > at + 12.0;
            over(0, x) && over(1, y)
        };
        let cubes = self.cubes().unwrap_or_default();
        let tops = cubes.iter().filter(|c| middle(c)).map(|c| c.hi[2]);
        tops.filter(|&h| h <= 20.0).fold(0.0, f32::max)
    }

    /// The top of it.
    pub fn height(self) -> f32 {
        let cubes = self.cubes().unwrap_or_default();
        cubes.iter().map(|c| c.hi[2]).fold(0.0, f32::max)
    }

    /// Where this tile starts in the whole, in units.
    pub fn corner(self) -> (f32, f32) {
        (f32::from(self.x) * UNIT, f32::from(self.y) * UNIT)
    }
}

/// Units across and down the footprint of a thing.
fn size(whole: Thing) -> (f32, f32) {
    let whole = match whole {
        Thing::Piece(whole) => whole,
        Thing::Cold(kind) => Furniture::Workshop(kind),
        _ => return (UNIT, UNIT),
    };
    let tiles = whole.footprint(Pos::new(8, 8, 0));
    let span = |of: fn(&Pos) -> i32| {
        let low = tiles.iter().map(of).min().unwrap_or(0);
        let high = tiles.iter().map(of).max().unwrap_or(0);
        (high - low + 1) as f32 * UNIT
    };
    (span(|p| p.x), span(|p| p.y))
}

/// What a box is made of. Wood takes the colour of what the piece was
/// built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stuff {
    Wood,
    DarkWood,
    Lumber,
    Log,
    LogEnd,
    Staves,
    Stone,
    PaleStone,
    Slate,
    Brick,
    Iron,
    Steel,
    Brass,
    Ember,
    Coal,
    Soot,
    Water,
    Brew,
    Foam,
    Liquor,
    Stew,
    Cloth,
    Thread,
    Red,
    Blue,
    Hide,
    Leather,
    Meat,
    Fat,
    Ham,
    Paper,
    Books,
    Bread,
    Green,
    Grain,
    Earth,
    /// What a stranger is wrapped in.
    Sacking,
    /// What is in a box or barrel, in the colour of it: loose or squared,
    /// a log and its sawn end, and something to drink.
    Load,
    Pole,
    PoleEnd,
    Wet,
    /// The dark inside of one, through a slot.
    Hollow,
    /// The stone or metal a statue is of, and its deep and its worn places.
    Carved,
    CarvedDark,
    CarvedLight,
    Ruby,
    Sapphire,
    Diamond,
    /// A cut gem, dyed by its own colour.
    Gem,
    /// Magma let into a bench, and what is left of it gone cold.
    Lava,
    Crust,
    Basalt,
}

/// A box: its near and far corners, in units from the north west corner of
/// the footprint and up from the floor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cube {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub stuff: Stuff,
    /// What dyes it, where that is not what the whole was built from.
    pub of: Option<MaterialId>,
    /// A slice of something round, whose edges are not drawn.
    round: bool,
}

impl Cube {
    /// Turned as [`super::iso::Frame::turn`] turns the map.
    fn turned(self, rot: u8, whole: (f32, f32)) -> Cube {
        let (a, b) = (
            turn(rot, whole, (self.lo[0], self.lo[1])),
            turn(rot, whole, (self.hi[0], self.hi[1])),
        );
        Cube {
            lo: [a.0.min(b.0), a.1.min(b.1), self.lo[2]],
            hi: [a.0.max(b.0), a.1.max(b.1), self.hi[2]],
            ..self
        }
    }

    /// The longest way through it, which the grain runs along.
    fn grain(self) -> usize {
        let long = |i: usize| self.hi[i] - self.lo[i];
        if long(2) > long(0).max(long(1)) {
            2
        } else if long(1) > long(0) {
            1
        } else {
            0
        }
    }

    /// What its face across `axis` shows and where on the texture `at` is.
    pub fn texel(self, axis: usize, at: [f32; 3]) -> (Stuff, f32, f32) {
        let grain = self.grain();
        let stuff = match self.stuff {
            Stuff::Log if axis == grain => Stuff::LogEnd,
            Stuff::Pole if axis == grain => Stuff::PoleEnd,
            other => other,
        };
        let (a, b) = [(1, 2), (0, 2), (0, 1)][axis];
        let along = b == grain && !stuff.upright();
        let (u, v) = if along {
            (at[b], at[a])
        } else if b == 2 {
            (at[a], UNIT - at[2])
        } else {
            (at[a], at[b])
        };
        (stuff, u, v)
    }
}

fn turn(rot: u8, (wide, deep): (f32, f32), (x, y): (f32, f32)) -> (f32, f32) {
    match rot % 4 {
        0 => (x, y),
        1 => (deep - y, x),
        2 => (wide - x, deep - y),
        _ => (y, wide - x),
    }
}

impl Stuff {
    /// Lit by itself.
    pub fn glows(self) -> bool {
        matches!(self, Stuff::Ember | Stuff::Lava)
    }

    /// Coloured by what the piece was built from.
    pub fn dyed(self) -> bool {
        self.carved()
            || matches!(
                self,
                Stuff::Wood
                    | Stuff::DarkWood
                    | Stuff::Staves
                    | Stuff::Load
                    | Stuff::Pole
                    | Stuff::PoleEnd
                    | Stuff::Wet
                    | Stuff::Gem
            )
    }

    fn carved(self) -> bool {
        matches!(self, Stuff::Carved | Stuff::CarvedDark | Stuff::CarvedLight)
    }

    /// Its texture has an up and a down.
    fn upright(self) -> bool {
        matches!(
            self,
            Stuff::Staves
                | Stuff::Thread
                | Stuff::Cloth
                | Stuff::Books
                | Stuff::Brick
                | Stuff::Meat
        )
    }

    /// The pixel at `(u, v)` of it, `u` along the grain, for a piece made
    /// of `made`.
    pub fn pixel(self, made: MaterialId, u: i32, v: i32) -> Rgb {
        let (u, v) = (u.rem_euclid(32), v.rem_euclid(32));
        let n = noise(u, v, self as i32 + 91);
        let fine = |base: Rgb, by: f32| scale(base, 1.0 - by + 2.0 * by * (n % 64) as f32 / 63.0);
        let coarse = |base: Rgb, by: f32| {
            let n = noise(u / 3, v / 2, self as i32 + 17) % 64;
            scale(base, 1.0 - by + 2.0 * by * n as f32 / 63.0)
        };
        let board = |base: Rgb| {
            let streak = 0.95 + (noise(u / 7, v, 5) % 16) as f32 / 150.0;
            let seam = if v % 7 == 6 { 0.74 } else { 1.0 };
            wood::furnish(scale(base, streak * seam), made, u, v)
        };
        match self {
            Stuff::Wood => board([140, 104, 66]),
            Stuff::DarkWood => board([92, 60, 38]),
            Stuff::Lumber => {
                let seam = if v % 4 == 3 { 0.78 } else { 1.0 };
                scale(coarse([206, 162, 102], 0.06), seam)
            }
            Stuff::Log => scale(
                coarse([112, 82, 56], 0.16),
                if v % 5 == 0 { 0.74 } else { 1.0 },
            ),
            Stuff::LogEnd => {
                let (a, b) = (u % 12 - 6, v % 12 - 6);
                let ring = (a * a + b * b) / 7 % 2 == 0;
                scale([214, 172, 112], if ring { 1.0 } else { 0.84 })
            }
            Stuff::Staves => match v {
                // Hoops near the foot and the brim.
                12..=13 | 26..=27 => scale([104, 106, 114], if v % 2 == 0 { 1.15 } else { 0.9 }),
                _ => {
                    let seam = if u % 4 == 0 { 0.72 } else { 1.0 };
                    wood::furnish(scale([128, 92, 56], seam), made, v, u)
                }
            },
            Stuff::Stone => coarse([138, 136, 132], 0.1),
            Stuff::PaleStone => fine([204, 200, 188], 0.05),
            Stuff::Slate => coarse([88, 90, 98], 0.08),
            Stuff::Brick => {
                let row = v / 4;
                let mortar = v % 4 == 3 || (u + row % 2 * 4) % 8 == 7;
                if mortar {
                    [96, 74, 62]
                } else {
                    let n = noise((u + row % 2 * 4) / 8, row, 3) % 32;
                    scale([160, 82, 60], 0.88 + n as f32 / 130.0)
                }
            }
            Stuff::Iron => fine([82, 86, 98], 0.07),
            Stuff::Steel => scale([190, 198, 210], if (u + v) % 9 < 2 { 1.14 } else { 1.0 }),
            Stuff::Brass => scale([204, 164, 72], if (u + v) % 7 == 0 { 1.15 } else { 1.0 }),
            Stuff::Ember => match noise(u / 2, v / 2, 7) % 6 {
                0 => [255, 226, 120],
                1 | 2 => [255, 168, 52],
                3 | 4 => [240, 112, 30],
                _ => [198, 66, 24],
            },
            Stuff::Coal => coarse([46, 44, 50], 0.35),
            Stuff::Soot => fine([30, 26, 26], 0.1),
            Stuff::Water => scale(
                [78, 132, 196],
                if (u / 3 + v) % 6 == 0 { 1.25 } else { 1.0 },
            ),
            Stuff::Brew => scale(
                [206, 138, 42],
                if (u / 3 + v) % 6 == 0 { 1.18 } else { 1.0 },
            ),
            Stuff::Foam => fine([244, 234, 206], 0.06),
            Stuff::Liquor => scale([112, 62, 36], if (u / 3 + v) % 5 == 0 { 1.3 } else { 1.0 }),
            Stuff::Stew => match noise(u / 2, v / 2, 9) % 7 {
                0 => [232, 190, 90],
                1 => [120, 160, 70],
                _ => [204, 104, 44],
            },
            Stuff::Cloth => match v % 6 {
                0 => [176, 58, 62],
                3 => [66, 98, 160],
                _ => scale([226, 216, 196], if u % 2 == 0 { 1.0 } else { 0.94 }),
            },
            Stuff::Thread => match u % 3 {
                0 => [92, 78, 70],
                _ => [236, 228, 208],
            },
            Stuff::Red => scale([190, 62, 62], if (u + v) % 4 == 0 { 0.78 } else { 1.0 }),
            Stuff::Blue => scale([72, 108, 176], if (u + v) % 4 == 0 { 0.78 } else { 1.0 }),
            Stuff::Hide => coarse([204, 158, 110], 0.07),
            Stuff::Leather => coarse([128, 76, 46], 0.08),
            // Ribs.
            Stuff::Meat => match v % 4 {
                0 if !n.is_multiple_of(5) => [226, 172, 158],
                _ => coarse([178, 50, 52], 0.08),
            },
            Stuff::Fat => fine([236, 222, 198], 0.04),
            Stuff::Ham => coarse([134, 66, 40], 0.14),
            Stuff::Paper => {
                let line = v % 3 == 1 && (3..29).contains(&(u % 32)) && !n.is_multiple_of(5);
                if line {
                    [150, 140, 128]
                } else {
                    [242, 236, 214]
                }
            }
            Stuff::Books => {
                const SPINES: [Rgb; 6] = [
                    [156, 50, 48],
                    [58, 86, 140],
                    [70, 116, 72],
                    [186, 146, 66],
                    [110, 66, 112],
                    [124, 80, 50],
                ];
                let spine = SPINES[(noise(u / 3, v / 10, 4) % 6) as usize];
                match v % 10 {
                    9 => [70, 50, 34],
                    0 => [34, 26, 22],
                    _ if u % 3 == 2 => scale(spine, 0.6),
                    3 => scale(spine, 1.5),
                    _ => spine,
                }
            }
            Stuff::Bread => coarse([214, 152, 80], 0.1),
            // Facets.
            Stuff::Ruby | Stuff::Sapphire | Stuff::Diamond => {
                let base = match self {
                    Stuff::Ruby => [236, 34, 72],
                    Stuff::Sapphire => [48, 108, 250],
                    _ => [206, 238, 255],
                };
                scale(base, [1.35, 1.0, 0.72, 1.0][((u + v) / 2 % 4) as usize])
            }
            Stuff::Gem => scale(
                super::pixel::goods_color(made),
                [1.35, 1.0, 0.72, 1.0][((u + v) / 2 % 4) as usize],
            ),
            Stuff::Green => coarse([104, 156, 70], 0.18),
            Stuff::Grain => fine([226, 202, 130], 0.12),
            Stuff::Earth => coarse([96, 74, 54], 0.22),
            Stuff::Sacking => fine([128, 108, 82], 0.1),
            Stuff::Load if material::class(made) == material::PLANKS => {
                let seam = if v % 4 == 3 { 0.7 } else { 1.0 };
                scale(goods_color(made), seam * wood::grain(made, u, v))
            }
            Stuff::Load => coarse(goods_color(made), 0.12),
            Stuff::Pole => {
                wood::bark(made, u, v).unwrap_or_else(|| scale(coarse([112, 82, 56], 0.16), 1.0))
            }
            Stuff::PoleEnd => wood::face(made).map_or([214, 172, 112], |c| scale(c, 1.12)),
            Stuff::Hollow => fine([52, 41, 34], 0.1),
            // Broad bright pools, with a darker skin in places.
            Stuff::Lava => match noise(u / 6, v / 5, 23) % 5 + noise(u / 2, v / 2, 29) % 3 {
                0 => [255, 226, 120],
                1 | 2 => [255, 176, 56],
                3 | 4 => [250, 132, 32],
                5 => [232, 96, 26],
                _ => [176, 56, 24],
            },
            Stuff::Crust => coarse([66, 50, 50], 0.22),
            Stuff::Basalt => coarse([62, 56, 66], 0.16),
            Stuff::Wet => scale(
                goods_color(made),
                if (u / 3 + v) % 6 == 0 { 1.25 } else { 1.0 },
            ),
            Stuff::Carved => fine(goods_color(made), 0.04),
            Stuff::CarvedDark => fine(scale(goods_color(made), 0.66), 0.04),
            Stuff::CarvedLight => fine(scale(goods_color(made), 1.16), 0.03),
        }
    }
}

/// A shape being put together.
#[derive(Default)]
pub(super) struct Kit(Vec<Cube>);

/// From and to, along one way.
pub(super) type Span = (f32, f32);

impl Kit {
    pub(super) fn cube(&mut self, stuff: Stuff, x: Span, y: Span, h: Span) -> &mut Kit {
        self.0.push(Cube {
            lo: [x.0, y.0, h.0],
            hi: [x.1, y.1, h.1],
            stuff,
            of: None,
            round: false,
        });
        self
    }

    /// A slice of something round.
    pub(super) fn curved(&mut self, stuff: Stuff, x: Span, y: Span, h: Span) -> &mut Kit {
        self.cube(stuff, x, y, h);
        self.0.last_mut().expect("just put").round = true;
        self
    }

    /// Dyes the last box by `of`.
    pub(super) fn of(&mut self, of: Option<MaterialId>) -> &mut Kit {
        self.of_last(1, of)
    }

    pub(super) fn of_last(&mut self, n: usize, of: Option<MaterialId>) -> &mut Kit {
        for cube in self.0.iter_mut().rev().take(n) {
            cube.of = of;
        }
        self
    }

    /// Slices of a disc of radius `r`: how far along, and half how wide.
    fn slices(r: f32) -> [(Span, f32); 5] {
        [
            (-1.0, -0.84, 0.5),
            (-0.84, -0.48, 0.82),
            (-0.48, 0.48, 1.0),
            (0.48, 0.84, 0.82),
            (0.84, 1.0, 0.5),
        ]
        .map(|(from, to, half)| ((from * r, to * r), half * r))
    }

    /// Something round standing on its end.
    pub(super) fn drum(&mut self, stuff: Stuff, (cx, cy): (f32, f32), r: f32, h: Span) -> &mut Kit {
        for ((from, to), half) in Kit::slices(r) {
            self.cube(stuff, (cx - half, cx + half), (cy + from, cy + to), h);
            self.0.last_mut().expect("just put").round = true;
        }
        self
    }

    /// A wheel on edge with its middle `up`, facing north and south.
    fn wheel(&mut self, stuff: Stuff, (cx, up): (f32, f32), r: f32, y: Span) -> &mut Kit {
        for ((from, to), half) in Kit::slices(r) {
            self.cube(stuff, (cx - half, cx + half), y, (up + from, up + to));
            self.0.last_mut().expect("just put").round = true;
        }
        self
    }

    /// The same, facing east and west.
    pub(super) fn wheel_x(
        &mut self,
        stuff: Stuff,
        (cy, up): (f32, f32),
        r: f32,
        x: Span,
    ) -> &mut Kit {
        for ((from, to), half) in Kit::slices(r) {
            self.cube(stuff, x, (cy - half, cy + half), (up + from, up + to));
            self.0.last_mut().expect("just put").round = true;
        }
        self
    }

    /// Teeth round a wheel facing north and south.
    fn teeth(
        &mut self,
        stuff: Stuff,
        (cx, up): (f32, f32),
        r: f32,
        half: f32,
        y: Span,
    ) -> &mut Kit {
        let n = 8;
        for i in 0..n {
            let a = i as f32 * std::f32::consts::TAU / n as f32;
            let (x, h) = (cx + a.cos() * r, up + a.sin() * r);
            self.cube(stuff, (x - half, x + half), y, (h - half, h + half));
        }
        self
    }

    /// Four legs under a top between `x` and `y`, up to `h`.
    fn legs(&mut self, stuff: Stuff, x: Span, y: Span, h: f32, thick: f32) -> &mut Kit {
        for (a, b) in [(x.0, x.0 + thick), (x.1 - thick, x.1)] {
            for (c, d) in [(y.0, y.0 + thick), (y.1 - thick, y.1)] {
                self.cube(stuff, (a, b), (c, d), (0.0, h));
            }
        }
        self
    }

    fn table(&mut self, x: Span, y: Span, h: f32) -> &mut Kit {
        self.legs(
            Stuff::DarkWood,
            (x.0 + 1.0, x.1 - 1.0),
            (y.0 + 1.0, y.1 - 1.0),
            h - 2.5,
            3.0,
        )
        .cube(Stuff::Wood, x, y, (h - 2.5, h))
    }

    /// A barrel, with `top` showing at its open brim.
    fn barrel(&mut self, at: (f32, f32), r: f32, h: f32, top: Stuff) -> &mut Kit {
        self.drum(Stuff::Staves, at, r, (0.0, h))
            .drum(top, at, r - 2.5, (h, h + 0.4))
    }
}

/// The boxes of a thing as it stands facing east, `None` for one that only
/// lies flat.
fn cubes(thing: Thing) -> Option<Vec<Cube>> {
    let mut kit = Kit::default();
    match thing {
        Thing::Piece(Furniture::Workshop(kind)) => bench(&mut kit, kind),
        Thing::Piece(Furniture::Ballista) => ballista(&mut kit),
        Thing::Piece(piece) => furnishing(&mut kit, piece)?,
        Thing::Mech(kind, on) => mechanism(&mut kit, kind, on)?,
        Thing::Bin(look) => look.build(&mut kit),
        Thing::Barrel => {
            kit.barrel((16.0, 16.0), 9.5, 19.0, Stuff::DarkWood).drum(
                Stuff::Lumber,
                (16.0, 20.0),
                1.8,
                (19.4, 20.4),
            );
        }
        Thing::Grave => grave(&mut kit),
        Thing::Coffin => shut_coffin(&mut kit),
        Thing::Pit(stage) => pit(&mut kit, stage),
        Thing::Statue(shows) => statues::statue(&mut kit, shows),
        Thing::LaidStatue => statues::lying(&mut kit),
        Thing::Cold(kind) => {
            bench(&mut kit, kind);
            for c in &mut kit.0 {
                c.stuff = match c.stuff {
                    Stuff::Ember => Stuff::Steel,
                    Stuff::Lava => Stuff::Crust,
                    other => other,
                };
            }
        }
    }
    Some(kit.0)
}

/// A gem on a plinth whose front is at `y`.
fn plinth_gem(y: f32) -> [[Span; 3]; 2] {
    [
        [(12.2, 19.8), (y - 1.0, y + 1.2), (0.3, 6.4)],
        [(13.6, 18.4), (y - 0.6, y + 2.2), (1.3, 6.9)],
    ]
}

/// The brass mount of a gem on a piece and the gem in it, each across, deep
/// and high: through the back of a chair, on the board of a bed, on a lid.
fn gem_spot(whole: Thing) -> Option<[[Span; 3]; 2]> {
    Some(match whole {
        Thing::Piece(Furniture::Chair) => [
            [(12.4, 19.6), (6.6, 10.4), (18.8, 26.2)],
            [(13.7, 18.3), (6.0, 11.4), (20.1, 24.9)],
        ],
        Thing::Piece(Furniture::Table) => [
            [(12.6, 19.4), (23.1, 29.9), (14.8, 15.8)],
            [(13.9, 18.1), (24.4, 28.6), (15.8, 17.4)],
        ],
        Thing::Piece(Furniture::Bed) => [
            [(12.0, 20.0), (2.0, 3.8), (12.9, 19.6)],
            [(13.5, 18.5), (2.2, 5.0), (14.1, 18.8)],
        ],
        Thing::Piece(Furniture::Coffin) => [
            [(20.9, 25.9), (6.9, 13.1), (10.0, 10.9)],
            [(21.5, 25.3), (7.9, 12.1), (10.9, 12.7)],
        ],
        Thing::Coffin => [
            [(12.5, 19.5), (7.0, 12.4), (13.5, 14.5)],
            [(13.9, 18.1), (7.8, 11.6), (14.5, 16.3)],
        ],
        // On the front of the plinth, which lies upward when the statue does.
        Thing::Statue(sim::Likeness::Fight(..)) => plinth_gem(26.5),
        Thing::Statue(_) | Thing::Piece(Furniture::Statue) => plinth_gem(25.5),
        Thing::LaidStatue => [
            [(12.4, 19.6), (25.0, 29.2), (7.0, 7.9)],
            [(13.7, 18.3), (25.7, 28.5), (7.9, 9.5)],
        ],
        Thing::Piece(Furniture::Chest) => [
            [(12.5, 19.5), (12.5, 19.5), (14.9, 15.9)],
            [(13.9, 18.1), (13.9, 18.1), (15.9, 17.5)],
        ],
        Thing::Piece(Furniture::Wardrobe) => [
            [(12.5, 19.5), (19.6, 21.3), (22.6, 29.3)],
            [(13.9, 18.1), (20.6, 22.3), (23.9, 28.0)],
        ],
        _ => return None,
    })
}

fn set_gem(cubes: &mut Vec<Cube>, gem: MaterialId, [mount, stone]: [[Span; 3]; 2]) {
    let mut k = Kit(std::mem::take(cubes));
    for (stuff, [x, y, h]) in [(Stuff::Brass, mount), (Stuff::Gem, stone)] {
        k.cube(stuff, x, y, h);
    }
    k.of(Some(gem));
    *cubes = k.0;
}

/// Every bench keeps the middle of its work tile low, for whoever works
/// there, and its tall parts thin, as people walk through it.
fn bench(k: &mut Kit, kind: WorkshopKind) {
    use Stuff::*;
    let all = (2.0, 94.0);
    let row = (1.0, 31.0);
    match kind {
        WorkshopKind::Stonecutter => {
            k.cube(Slate, all, all, (0.0, 1.0));
            // A rough boulder, a clean block split off it with wedges.
            k.cube(Stone, (5.0, 36.0), (4.0, 34.0), (1.0, 14.0))
                .cube(Stone, (8.0, 30.0), (6.0, 28.0), (14.0, 24.0))
                .cube(Soot, (36.0, 38.0), (7.0, 33.0), (1.0, 11.0))
                .cube(PaleStone, (38.0, 52.0), (6.0, 34.0), (1.0, 14.0));
            for y in [10.0, 19.0, 28.0] {
                k.cube(Steel, (35.0, 39.0), (y, y + 2.5), (11.0, 17.0));
            }
            // Finished blocks, stacked.
            for (x, y, h) in [
                (59.0, 6.0, 1.0),
                (76.0, 6.0, 1.0),
                (67.0, 7.0, 11.0),
                (76.0, 23.0, 1.0),
            ] {
                k.cube(PaleStone, (x, x + 16.0), (y, y + 15.0), (h, h + 10.0));
            }
            // A mallet and a chisel on a block being dressed.
            k.cube(PaleStone, (6.0, 38.0), (60.0, 86.0), (1.0, 12.0))
                .cube(DarkWood, (9.0, 18.0), (63.0, 73.0), (12.0, 20.0))
                .cube(Lumber, (18.0, 34.0), (66.5, 69.5), (14.5, 17.5))
                .cube(Steel, (11.0, 31.0), (78.0, 81.0), (12.0, 14.5));
            // Chips.
            for (x, y) in [
                (46.0, 52.0),
                (54.0, 66.0),
                (66.0, 56.0),
                (74.0, 76.0),
                (48.0, 82.0),
                (84.0, 62.0),
            ] {
                k.cube(PaleStone, (x, x + 5.0), (y, y + 4.0), (1.0, 3.5));
            }
        }
        WorkshopKind::MagmaSmelter => {
            k.cube(Stone, all, all, (0.0, 1.0));
            // A round crucible bound in iron, full to the brim.
            k.drum(Basalt, (32.0, 29.0), 25.0, (1.0, 20.0))
                .drum(Iron, (32.0, 29.0), 26.0, (20.0, 23.0))
                .drum(Lava, (32.0, 29.0), 20.0, (23.0, 23.5));
            // Its front stands on posts, the heat showing between them.
            k.cube(Lava, (16.0, 48.0), (44.0, 56.0), (1.0, 13.0)).cube(
                Basalt,
                (14.0, 50.0),
                (44.0, 58.0),
                (13.0, 17.0),
            );
            for x in [14.0, 24.5, 35.0, 45.5] {
                k.cube(Basalt, (x, x + 4.5), (44.0, 58.0), (1.0, 13.0));
            }
            // It runs down a spout and along to the moulds.
            k.cube(Basalt, (54.0, 82.0), (20.0, 36.0), (1.0, 16.0))
                .cube(Lava, (48.0, 60.0), (25.0, 31.0), (16.0, 24.0))
                .cube(Lava, (58.0, 78.0), (24.0, 32.0), (16.0, 17.0))
                .cube(Lava, (71.0, 79.0), (32.0, 68.0), (1.0, 4.0))
                .cube(Basalt, (66.0, 71.0), (36.0, 68.0), (1.0, 6.0))
                .cube(Basalt, (79.0, 84.0), (36.0, 68.0), (1.0, 6.0))
                .cube(Iron, (6.0, 88.0), (66.0, 90.0), (1.0, 7.0));
            for (x, in_it) in [(11.0, Steel), (30.0, Steel), (49.0, Lava), (68.0, Lava)] {
                k.cube(in_it, (x, x + 14.0), (70.0, 86.0), (7.0, 7.5));
            }
        }
        WorkshopKind::Smelter => {
            k.cube(Stone, all, all, (0.0, 1.0));
            k.cube(Brick, (18.0, 78.0), (4.0, 32.0), (1.0, 17.0))
                .cube(Brick, (28.0, 68.0), (6.0, 26.0), (17.0, 21.0))
                .cube(Brick, (38.0, 58.0), (7.0, 21.0), (21.0, 29.7))
                .cube(Soot, (41.0, 55.0), (10.0, 18.0), (29.7, 30.0));
            // The glowing mouth and the metal running out of it.
            k.cube(Soot, (36.0, 60.0), (32.0, 33.0), (1.0, 15.0))
                .cube(Ember, (39.0, 57.0), (33.0, 34.0), (1.0, 12.0))
                .cube(Ember, (45.0, 51.0), (34.0, 66.0), (1.0, 2.0))
                .cube(Stone, (41.0, 45.0), (36.0, 66.0), (1.0, 3.0))
                .cube(Stone, (51.0, 55.0), (36.0, 66.0), (1.0, 3.0))
                .cube(Iron, (36.0, 60.0), (66.0, 84.0), (1.0, 5.0))
                .cube(Ember, (39.0, 57.0), (69.0, 81.0), (5.0, 5.4));
            // Ore one side, bars the other.
            k.cube(Coal, (5.0, 27.0), (52.0, 78.0), (1.0, 6.0)).cube(
                Coal,
                (9.0, 22.0),
                (56.0, 72.0),
                (6.0, 11.0),
            );
            for (y, h) in [
                (56.0, 1.0),
                (65.0, 1.0),
                (74.0, 1.0),
                (60.5, 6.0),
                (69.5, 6.0),
            ] {
                k.cube(Brass, (69.0, 89.0), (y, y + 7.0), (h, h + 5.0));
            }
        }
        WorkshopKind::Carpenter => {
            k.cube(Wood, all, all, (0.0, 1.0));
            // A bench with a vice, and a saw lying on it.
            k.table((6.0, 76.0), (6.0, 28.0), 15.0)
                .cube(Iron, (8.0, 14.0), (28.0, 33.0), (9.0, 15.0))
                .cube(Steel, (28.0, 58.0), (13.0, 15.0), (15.0, 22.0))
                .cube(Red, (58.0, 67.0), (12.0, 16.0), (15.0, 24.0))
                .cube(Lumber, (12.0, 24.0), (10.0, 24.0), (15.0, 17.0));
            // A log over two trestles.
            for x in [14.0, 48.0] {
                k.cube(DarkWood, (x, x + 4.0), (58.0, 62.0), (1.0, 12.0))
                    .cube(DarkWood, (x, x + 4.0), (78.0, 82.0), (1.0, 12.0))
                    .cube(DarkWood, (x, x + 4.0), (58.0, 82.0), (8.0, 11.0));
            }
            k.cube(Log, (6.0, 62.0), (64.0, 76.0), (11.0, 21.0));
            // Sawn planks.
            for (i, h) in [1.0, 4.0, 7.0, 10.0].into_iter().enumerate() {
                let in_ = i as f32 * 1.5;
                k.cube(
                    Lumber,
                    (72.0 + in_, 91.0),
                    (38.0 + in_, 90.0 - in_),
                    (h, h + 2.6),
                );
            }
        }
        WorkshopKind::MagmaForge => {
            k.cube(Stone, all, all, (0.0, 1.0));
            // A long trough of magma with slots down its front.
            k.cube(Basalt, (4.0, 92.0), (4.0, 10.0), (1.0, 18.0))
                .cube(Basalt, (4.0, 92.0), (30.0, 35.0), (1.0, 11.0))
                .cube(Basalt, (4.0, 10.0), (10.0, 30.0), (1.0, 14.0))
                .cube(Basalt, (86.0, 92.0), (10.0, 30.0), (1.0, 14.0))
                .cube(Lava, (10.0, 86.0), (10.0, 30.0), (1.0, 12.0));
            for x in [12.0, 32.0, 52.0, 72.0] {
                k.cube(Lava, (x, x + 12.0), (34.0, 36.0), (3.0, 8.0));
            }
            // An iron frame over it holds a blade in the heat.
            k.cube(Iron, (18.0, 23.0), (4.0, 9.0), (18.0, 27.0))
                .cube(Iron, (73.0, 78.0), (4.0, 9.0), (18.0, 27.0))
                .cube(Iron, (16.0, 80.0), (4.0, 9.0), (26.0, 30.0))
                .cube(Iron, (46.0, 50.0), (9.0, 20.0), (26.0, 29.0))
                .cube(Iron, (46.5, 49.5), (17.0, 20.0), (14.0, 26.0))
                .cube(Steel, (36.0, 60.0), (16.0, 21.0), (12.0, 15.0));
            // A great anvil with two horns, a hot blade on it.
            k.cube(Basalt, (14.0, 46.0), (62.0, 84.0), (1.0, 7.0))
                .cube(Iron, (20.0, 40.0), (66.0, 80.0), (7.0, 11.0))
                .cube(Iron, (14.0, 46.0), (64.0, 82.0), (11.0, 17.0))
                .cube(Iron, (46.0, 53.0), (67.0, 79.0), (12.5, 17.0))
                .cube(Iron, (53.0, 58.0), (70.0, 76.0), (14.5, 17.0))
                .cube(Iron, (6.0, 14.0), (69.0, 77.0), (13.0, 17.0))
                .cube(Ember, (18.0, 42.0), (71.0, 75.0), (17.0, 18.5));
            // A stone trough of water.
            k.cube(Basalt, (70.0, 90.0), (56.0, 88.0), (1.0, 10.0))
                .cube(Water, (73.0, 87.0), (59.0, 85.0), (10.0, 10.5));
        }
        WorkshopKind::Forge => {
            k.cube(Stone, all, all, (0.0, 1.0));
            // The hearth under its hood.
            k.cube(Brick, (5.0, 47.0), (4.0, 32.0), (1.0, 13.0))
                .cube(Ember, (10.0, 42.0), (9.0, 29.0), (13.0, 15.0))
                .cube(Coal, (10.0, 20.0), (9.0, 16.0), (15.0, 17.0))
                .cube(Brick, (5.0, 47.0), (4.0, 8.0), (13.0, 22.0))
                .cube(Brick, (17.0, 35.0), (4.0, 14.0), (22.0, 30.0));
            // Bellows, blowing in from the side.
            k.cube(Iron, (47.0, 56.0), (16.0, 20.0), (8.0, 11.0))
                .cube(DarkWood, (56.0, 88.0), (8.0, 28.0), (1.0, 4.0))
                .cube(Leather, (58.0, 86.0), (9.0, 27.0), (4.0, 12.0))
                .cube(DarkWood, (56.0, 88.0), (8.0, 28.0), (12.0, 14.5))
                .cube(DarkWood, (84.0, 93.0), (16.0, 20.0), (14.5, 17.0));
            // The anvil on its stump, a hammer on it.
            k.cube(Log, (50.0, 72.0), (58.0, 78.0), (1.0, 8.0))
                .cube(Iron, (54.0, 68.0), (62.0, 74.0), (8.0, 11.0))
                .cube(Iron, (50.0, 74.0), (62.0, 74.0), (11.0, 16.0))
                .cube(Iron, (74.0, 82.0), (64.5, 71.5), (12.5, 16.0))
                .cube(Iron, (82.0, 87.0), (66.0, 70.0), (14.0, 16.0))
                .cube(Ember, (54.0, 66.0), (66.0, 69.0), (16.0, 17.5));
            // Water to quench in.
            k.barrel((20.0, 70.0), 12.0, 14.0, Water);
        }
        WorkshopKind::Kitchen => {
            k.cube(PaleStone, all, all, (0.0, 1.0));
            // A range, its mouth alight, a pot and a pan on it.
            k.cube(Brick, (5.0, 46.0), (4.0, 28.0), (1.0, 13.0))
                .cube(Iron, (4.0, 47.0), (3.0, 29.0), (13.0, 15.0))
                .cube(Ember, (12.0, 26.0), (28.0, 29.0), (2.0, 9.0))
                .cube(Brick, (36.0, 45.0), (4.0, 12.0), (15.0, 30.0))
                .drum(Iron, (16.0, 15.0), 7.5, (15.0, 23.0))
                .drum(Steel, (16.0, 15.0), 5.5, (23.0, 24.5))
                .drum(Iron, (35.0, 20.0), 5.5, (15.0, 17.0))
                .cube(Iron, (40.0, 50.0), (19.0, 21.0), (15.5, 17.0));
            // A cauldron over a fire.
            k.cube(Ember, (14.0, 34.0), (60.0, 80.0), (1.0, 3.0))
                .drum(Iron, (24.0, 70.0), 13.0, (5.0, 16.0))
                .drum(Stew, (24.0, 70.0), 10.5, (16.0, 16.5));
            // A table of bread and greens.
            k.table((58.0, 92.0), (44.0, 88.0), 13.0)
                .cube(Bread, (62.0, 76.0), (48.0, 56.0), (13.0, 19.0))
                .cube(Bread, (62.0, 76.0), (60.0, 68.0), (13.0, 19.0))
                .drum(Green, (84.0, 54.0), 5.5, (13.0, 20.0))
                .drum(Red, (83.0, 68.0), 4.0, (13.0, 18.0))
                .cube(Fat, (64.0, 78.0), (74.0, 84.0), (13.0, 17.0))
                .cube(Steel, (82.0, 84.0), (76.0, 86.0), (13.0, 14.5));
        }
        WorkshopKind::Brewery => {
            k.cube(Wood, all, all, (0.0, 1.0));
            // The vat, full and foaming, and a paddle in it.
            k.drum(Staves, (28.0, 26.0), 23.0, (1.0, 21.0))
                .drum(Brew, (28.0, 26.0), 19.5, (21.0, 21.5))
                .drum(Foam, (22.0, 21.0), 8.0, (21.5, 23.0))
                .cube(Lumber, (36.0, 38.5), (28.0, 30.5), (21.0, 30.0));
            k.barrel((72.0, 15.0), 11.0, 20.0, DarkWood)
                .barrel((82.0, 38.0), 11.0, 20.0, DarkWood);
            // A barrel on its side in a cradle, with a tap and a mug.
            k.cube(DarkWood, (8.0, 52.0), (64.0, 68.0), (1.0, 5.0))
                .cube(DarkWood, (8.0, 52.0), (80.0, 84.0), (1.0, 5.0));
            k.wheel_x(Wood, (74.0, 14.0), 11.5, (8.0, 52.0))
                .wheel_x(Iron, (74.0, 14.0), 12.0, (14.0, 17.0))
                .wheel_x(Iron, (74.0, 14.0), 12.0, (43.0, 46.0))
                .wheel_x(DarkWood, (74.0, 14.0), 9.0, (52.0, 52.6))
                .cube(Brass, (52.0, 58.0), (72.5, 75.5), (8.0, 11.0))
                .drum(Steel, (62.0, 74.0), 4.5, (1.0, 8.0))
                .drum(Foam, (62.0, 74.0), 3.5, (8.0, 9.0));
            // Sacks of grain.
            k.cube(Hide, (74.0, 90.0), (62.0, 76.0), (1.0, 10.0)).cube(
                Grain,
                (77.0, 87.0),
                (65.0, 73.0),
                (10.0, 11.0),
            );
        }
        WorkshopKind::Loom => {
            k.cube(Wood, all, all, (0.0, 1.0));
            // The upright frame, warp above and cloth below.
            for x in [10.0, 82.0] {
                k.cube(Lumber, (x, x + 5.0), (14.0, 20.0), (1.0, 30.0))
                    .cube(Lumber, (x, x + 5.0), (8.0, 36.0), (1.0, 4.0));
            }
            k.cube(Lumber, (8.0, 89.0), (14.0, 20.0), (26.0, 30.0))
                .cube(Thread, (16.0, 81.0), (16.0, 18.0), (11.0, 26.0))
                .cube(Lumber, (12.0, 85.0), (18.0, 21.0), (17.0, 19.0))
                .cube(Cloth, (16.0, 81.0), (16.0, 19.0), (4.0, 11.0))
                .cube(Cloth, (16.0, 81.0), (19.0, 29.0), (3.0, 8.0))
                .cube(Cloth, (16.0, 81.0), (29.0, 38.0), (1.0, 3.5));
            // A stool, and baskets of yarn.
            k.table((38.0, 60.0), (64.0, 78.0), 9.0);
            k.drum(Hide, (18.0, 70.0), 12.0, (1.0, 7.0))
                .drum(Red, (14.0, 66.0), 5.5, (7.0, 12.0))
                .drum(Blue, (23.0, 68.0), 5.5, (7.0, 11.0))
                .drum(Foam, (17.0, 75.0), 5.0, (7.0, 12.0));
            for (y, h, stuff) in [(56.0, 1.0, Blue), (68.0, 1.0, Red), (62.0, 9.0, Cloth)] {
                k.cube(stuff, (68.0, 92.0), (y, y + 10.0), (h, h + 8.0));
            }
        }
        WorkshopKind::Butcher => {
            k.cube(Stone, (1.0, 95.0), row, (0.0, 1.0));
            // The block and a cleaver sunk in it.
            k.drum(DarkWood, (15.0, 18.0), 12.0, (1.0, 12.0))
                .drum(Lumber, (15.0, 18.0), 11.0, (12.0, 12.5))
                .cube(Meat, (6.0, 16.0), (19.0, 26.0), (12.5, 16.0))
                .cube(Steel, (11.0, 21.0), (13.5, 15.0), (12.5, 20.0))
                .cube(DarkWood, (21.0, 28.0), (13.0, 15.5), (17.0, 20.0));
            // Carcasses on hooks.
            for x in [33.0, 90.0] {
                k.cube(DarkWood, (x, x + 4.0), (5.0, 10.0), (1.0, 30.0));
            }
            k.cube(DarkWood, (33.0, 94.0), (6.0, 9.0), (26.5, 30.0));
            for (x, low) in [(41.0, 9.0), (57.0, 5.0), (75.0, 8.0)] {
                k.cube(Steel, (x + 4.0, x + 6.0), (6.5, 8.5), (23.0, 26.5))
                    .cube(Meat, (x + 2.0, x + 8.0), (5.0, 10.0), (19.0, 23.0))
                    .cube(Meat, (x - 1.0, x + 11.0), (3.5, 11.5), (low + 4.0, 19.0))
                    .cube(Fat, (x - 2.0, x + 1.0), (4.5, 10.5), (low, low + 7.0))
                    .cube(Fat, (x + 9.0, x + 12.0), (4.5, 10.5), (low, low + 7.0));
            }
        }
        WorkshopKind::Smokehouse => {
            k.cube(Stone, (1.0, 95.0), row, (0.0, 1.0));
            // A hut with a stepped roof, hams hung before its smoking fire.
            k.cube(DarkWood, (3.0, 8.0), (1.0, 14.0), (1.0, 22.0))
                .cube(DarkWood, (62.0, 67.0), (1.0, 14.0), (1.0, 22.0))
                .cube(Wood, (8.0, 62.0), (1.0, 2.5), (1.0, 22.0))
                .cube(Soot, (8.0, 62.0), (2.5, 3.5), (1.0, 22.0))
                .cube(Ember, (11.0, 59.0), (12.0, 24.0), (1.0, 4.0))
                .cube(Log, (15.0, 54.0), (19.0, 23.0), (2.0, 6.5))
                .cube(DarkWood, (3.0, 67.0), (11.0, 13.5), (20.0, 22.5));
            for x in [15.0, 27.0, 39.0, 51.0] {
                k.cube(Fat, (x + 1.5, x + 3.5), (11.5, 13.0), (18.0, 20.0))
                    .cube(Ham, (x, x + 5.0), (10.0, 15.0), (14.5, 18.5))
                    .cube(Ham, (x - 2.0, x + 7.0), (9.0, 16.0), (8.0, 14.5));
            }
            k.cube(Wood, (1.0, 69.0), (1.0, 9.0), (22.0, 25.0))
                .cube(Wood, (9.0, 61.0), (1.0, 8.0), (25.0, 27.5))
                .cube(Soot, (28.0, 42.0), (2.0, 7.0), (27.5, 30.0));
            // Firewood.
            for (y, h) in [
                (4.0, 1.0),
                (12.0, 1.0),
                (20.0, 1.0),
                (8.0, 8.0),
                (16.0, 8.0),
            ] {
                k.cube(Log, (72.0, 93.0), (y, y + 7.0), (h, h + 6.5));
            }
        }
        WorkshopKind::Mechanic => {
            k.cube(Stone, (1.0, 95.0), row, (0.0, 1.0));
            // A great gear leaning at the back, small ones on the bench.
            k.wheel(Brass, (77.0, 15.3), 12.0, (4.0, 8.0))
                .teeth(Brass, (77.0, 15.3), 13.0, 1.6, (4.0, 8.0))
                .wheel(DarkWood, (77.0, 15.3), 7.0, (8.0, 8.6))
                .wheel(Brass, (77.0, 15.3), 3.5, (8.0, 11.0));
            k.table((3.0, 60.0), (5.0, 27.0), 12.0)
                .drum(Brass, (14.0, 16.0), 7.0, (12.0, 14.5))
                .drum(Iron, (14.0, 16.0), 2.5, (14.5, 20.0))
                .drum(Iron, (28.0, 20.0), 5.0, (12.0, 14.0))
                .drum(Brass, (28.0, 20.0), 2.0, (14.0, 16.0));
            k.cube(Iron, (44.0, 56.0), (10.0, 20.0), (12.0, 15.0))
                .cube(Iron, (44.0, 48.0), (10.0, 20.0), (15.0, 21.0))
                .cube(Iron, (52.0, 56.0), (10.0, 20.0), (15.0, 21.0))
                .cube(Steel, (56.0, 63.0), (14.0, 16.0), (16.0, 18.0));
            k.drum(Iron, (88.0, 23.0), 6.0, (1.0, 4.0))
                .drum(Brass, (88.0, 23.0), 2.5, (4.0, 7.0));
        }
        WorkshopKind::Tannery => {
            k.cube(Stone, (1.0, 95.0), row, (0.0, 1.0));
            // A skin laced into a frame that leans back.
            let skin = [
                (20.0, 30.0),
                (18.0, 32.0),
                (9.0, 41.0),
                (11.0, 39.0),
                (17.0, 33.0),
                (16.0, 34.0),
                (9.0, 41.0),
                (10.0, 40.0),
            ];
            let slope = |i: usize| {
                let (y, h) = (3.0 + 3.0 * i as f32, 27.0 - 3.0 * i as f32);
                ((y, y + 3.0), (h - 3.0, h))
            };
            for (i, x) in skin.into_iter().enumerate() {
                let (y, h) = slope(i);
                k.cube(Hide, x, y, h)
                    .cube(DarkWood, (2.0, 6.0), y, (h.0, h.1 + 1.0))
                    .cube(DarkWood, (44.0, 48.0), y, (h.0, h.1 + 1.0));
                if matches!(i, 2 | 3 | 6 | 7) {
                    k.cube(Fat, (6.0, x.0), (y.0 + 1.0, y.0 + 2.0), (h.1 - 1.5, h.1))
                        .cube(Fat, (x.1, 44.0), (y.0 + 1.0, y.0 + 2.0), (h.1 - 1.5, h.1));
                }
            }
            k.cube(DarkWood, (2.0, 48.0), (1.0, 4.0), (26.0, 30.0))
                .cube(DarkWood, (2.0, 48.0), (27.0, 30.0), (1.0, 5.0))
                .cube(DarkWood, (2.0, 6.0), (1.0, 4.0), (1.0, 26.0))
                .cube(DarkWood, (44.0, 48.0), (1.0, 4.0), (1.0, 26.0));
            // Another hung down the back of it.
            k.cube(Hide, (13.0, 37.0), (0.2, 1.0), (9.0, 30.0)).cube(
                Hide,
                (17.0, 33.0),
                (0.2, 1.0),
                (4.0, 9.0),
            );
            // A vat of bark liquor with a skin hung over the brim.
            k.drum(Staves, (76.0, 17.0), 14.0, (1.0, 14.0))
                .drum(Liquor, (76.0, 17.0), 11.5, (14.0, 14.2))
                .cube(Hide, (78.0, 88.0), (18.0, 31.5), (14.0, 15.5))
                .cube(Hide, (78.0, 88.0), (30.5, 31.6), (5.0, 15.5))
                .cube(Lumber, (64.0, 67.0), (8.0, 11.0), (14.0, 28.0));
        }
        WorkshopKind::Scriptorium => {
            k.cube(Wood, (1.0, 95.0), row, (0.0, 1.0));
            // A shelf of books.
            k.cube(DarkWood, (3.0, 31.0), (2.0, 13.0), (1.0, 30.0))
                .cube(Books, (5.0, 29.0), (13.0, 13.6), (2.0, 29.0));
            // A sloped desk with an open book, ink and a candle.
            k.table((38.0, 80.0), (4.0, 22.0), 11.0)
                .cube(Wood, (40.0, 68.0), (4.0, 15.0), (11.0, 14.0))
                .cube(Wood, (40.0, 68.0), (4.0, 9.0), (14.0, 17.0))
                .cube(Paper, (42.0, 53.5), (5.0, 9.5), (17.0, 18.0))
                .cube(Paper, (54.5, 66.0), (5.0, 9.5), (17.0, 18.0))
                .cube(Paper, (42.0, 53.5), (9.0, 15.5), (14.0, 15.5))
                .cube(Paper, (54.5, 66.0), (9.0, 15.5), (14.0, 15.5))
                .cube(Soot, (70.0, 74.0), (14.0, 18.0), (11.0, 14.0))
                .cube(Fat, (74.0, 77.0), (7.0, 10.0), (11.0, 19.0))
                .cube(Ember, (74.5, 76.5), (7.5, 9.5), (19.0, 22.5));
            // Rolled sheets in a basket.
            k.drum(Hide, (88.0, 16.0), 6.5, (1.0, 10.0));
            for (x, y, h) in [(84.0, 13.0, 19.0), (88.0, 12.0, 22.0), (88.0, 17.0, 17.0)] {
                k.cube(Fat, (x, x + 3.0), (y, y + 3.0), (10.0, h));
            }
        }
        WorkshopKind::Jeweler => {
            k.cube(Slate, (1.0, 95.0), row, (0.0, 1.0));
            // A wheel on its stand, turned by a treadle, a trough under it.
            k.cube(DarkWood, (4.0, 30.0), (6.0, 28.0), (1.0, 4.0)).cube(
                Water,
                (9.0, 25.0),
                (9.0, 25.0),
                (4.0, 5.0),
            );
            for y in [6.0, 24.0] {
                k.cube(DarkWood, (14.0, 20.0), (y, y + 4.0), (4.0, 19.0));
            }
            k.wheel(PaleStone, (17.0, 18.0), 11.8, (12.0, 21.0))
                .wheel(Iron, (17.0, 18.0), 2.5, (10.0, 27.0))
                .cube(Iron, (17.0, 25.0), (27.0, 29.0), (17.0, 19.0))
                .cube(DarkWood, (23.0, 25.0), (29.0, 31.5), (16.0, 20.0));
            // A bench, a clamp holding a stone, and a lens over it.
            k.table((36.0, 93.0), (5.0, 27.0), 12.0)
                .cube(Iron, (44.0, 54.0), (12.0, 20.0), (12.0, 15.0))
                .cube(Iron, (47.0, 51.0), (14.0, 18.0), (15.0, 18.0))
                .cube(Sapphire, (47.5, 50.5), (14.5, 17.5), (18.0, 19.5))
                .cube(Sapphire, (46.0, 52.0), (13.0, 19.0), (19.5, 22.0))
                .cube(Sapphire, (47.0, 51.0), (14.0, 18.0), (22.0, 23.5))
                .cube(Brass, (40.0, 42.0), (7.0, 9.0), (12.0, 30.0))
                .cube(Brass, (42.0, 49.0), (7.0, 9.0), (28.0, 30.0))
                .cube(Foam, (46.0, 54.0), (7.0, 17.0), (27.0, 28.5));
            // Cut stones in a lined tray, rough ones in a bowl.
            k.cube(DarkWood, (59.0, 77.0), (8.0, 25.0), (12.0, 14.0))
                .cube(Cloth, (60.5, 75.5), (9.5, 23.5), (14.0, 14.6));
            for (i, stuff) in [Ruby, Diamond, Sapphire, Diamond, Sapphire, Ruby]
                .into_iter()
                .enumerate()
            {
                let (x, y) = (62.0 + 4.6 * (i % 3) as f32, 11.0 + 6.5 * (i / 3) as f32);
                k.cube(stuff, (x, x + 3.4), (y, y + 3.4), (14.6, 15.8))
                    .cube(stuff, (x + 0.8, x + 2.6), (y + 0.8, y + 2.6), (15.8, 17.0));
            }
            k.drum(Brass, (85.0, 15.0), 6.5, (12.0, 16.0))
                .drum(Coal, (85.0, 15.0), 5.0, (16.0, 17.5))
                .cube(Ruby, (81.5, 84.5), (12.0, 15.0), (17.0, 20.5))
                .cube(Sapphire, (85.5, 88.5), (15.5, 18.5), (17.0, 20.0));
        }
        WorkshopKind::Quern => {
            // Two hand-turned stones on a stool, flour round them.
            k.legs(DarkWood, (5.0, 27.0), (7.0, 29.0), 6.0, 4.0)
                .cube(Wood, (3.0, 29.0), (5.0, 31.0), (6.0, 8.0))
                .drum(Grain, (16.0, 18.0), 12.0, (8.0, 9.0))
                .drum(Stone, (16.0, 18.0), 10.5, (8.0, 13.0))
                .drum(PaleStone, (16.0, 18.0), 9.5, (13.0, 17.5))
                .drum(Soot, (16.0, 18.0), 2.5, (17.5, 17.7))
                .cube(DarkWood, (21.0, 23.5), (19.0, 21.5), (17.5, 27.0));
        }
        WorkshopKind::Millstone => {
            // An edge runner: a stone on its rim, rolling round a post.
            k.drum(Stone, (16.0, 17.0), 14.5, (0.0, 5.0))
                .drum(Grain, (16.0, 17.0), 12.5, (5.0, 5.6))
                .wheel_x(PaleStone, (17.0, 15.0), 10.0, (18.5, 25.5))
                .wheel_x(Iron, (17.0, 15.0), 2.5, (25.5, 28.0))
                .cube(DarkWood, (8.0, 18.5), (15.5, 18.5), (13.5, 16.5))
                .cube(DarkWood, (7.0, 11.5), (15.0, 19.5), (5.0, 30.0));
        }
        WorkshopKind::Saw => {
            // A toothed round blade up through a table, a log half cut.
            k.table((1.0, 31.0), (6.0, 30.0), 10.0)
                .wheel(Steel, (19.0, 14.0), 10.0, (16.5, 18.0))
                .teeth(Steel, (19.0, 14.0), 10.5, 1.6, (16.5, 18.0))
                .wheel(Iron, (19.0, 14.0), 3.0, (15.5, 19.0));
            k.cube(Log, (1.0, 15.0), (19.5, 27.5), (10.0, 17.0)).cube(
                Log,
                (1.0, 15.0),
                (8.0, 15.0),
                (10.0, 17.0),
            );
        }
        WorkshopKind::TripHammer => {
            // A beam on a pivot, its iron head over the anvil.
            k.cube(Log, (1.0, 15.0), (11.0, 25.0), (0.0, 5.0))
                .cube(Iron, (2.0, 14.0), (12.0, 24.0), (5.0, 9.0))
                .cube(Ember, (4.0, 12.0), (16.0, 20.0), (9.0, 10.5))
                .cube(Iron, (2.0, 13.0), (12.0, 24.0), (14.0, 20.0))
                .cube(Iron, (4.0, 11.0), (14.5, 21.5), (20.0, 28.0))
                .cube(Lumber, (11.0, 31.0), (15.5, 20.5), (21.0, 26.0));
            for y in [10.0, 22.0] {
                k.cube(DarkWood, (19.0, 24.0), (y, y + 4.0), (0.0, 28.0));
            }
            k.cube(Brass, (20.0, 23.0), (9.0, 27.0), (22.0, 25.0));
        }
    }
}

/// A bow as wide as the engine laid across a stock, a bolt on the string.
fn ballista(k: &mut Kit) {
    use Stuff::*;
    for x in [20.0, 62.0] {
        k.cube(DarkWood, (x, x + 6.0), (30.0, 66.0), (0.0, 4.0))
            .cube(DarkWood, (x, x + 6.0), (38.0, 43.0), (4.0, 14.0))
            .cube(DarkWood, (x, x + 6.0), (53.0, 58.0), (4.0, 14.0));
    }
    k.cube(Wood, (6.0, 84.0), (43.0, 53.0), (13.0, 18.0));
    // Each arm of the bow sweeps back, the string on to the catch.
    for side in [-1.0, 1.0] {
        let mut across = |stuff, x: Span, y: Span, h: Span| {
            let (a, b) = (48.0 + side * y.0, 48.0 + side * y.1);
            k.cube(stuff, x, (a.min(b), a.max(b)), h);
        };
        across(Iron, (68.0, 78.0), (4.0, 12.0), (12.0, 23.0));
        for i in 0..12 {
            let (i, y) = (i as f32, 12.0 + 2.8 * i as f32);
            let x = 70.0 - i * i * 0.11;
            across(DarkWood, (x - 2.5, x + 3.5), (y, y + 2.8), (15.5, 20.0));
            let x = 29.0 + 2.25 * i;
            across(
                Fat,
                (x, x + 2.25),
                (1.0 + 3.7 * i, 4.7 + 3.7 * i),
                (18.0, 19.5),
            );
        }
    }
    k.cube(Lumber, (28.0, 90.0), (46.5, 49.5), (18.5, 21.0))
        .cube(Steel, (88.0, 95.0), (45.0, 51.0), (18.0, 21.5))
        .cube(Red, (28.0, 35.0), (44.5, 51.5), (19.0, 20.5));
    // The winch.
    k.wheel(Iron, (10.0, 15.0), 6.0, (36.0, 39.0))
        .wheel(Iron, (10.0, 15.0), 6.0, (57.0, 60.0))
        .cube(DarkWood, (8.5, 11.5), (34.0, 62.0), (13.5, 16.5));
    // Bolts on a rack at one hand, a chest of spares at the other.
    k.cube(DarkWood, (5.0, 8.0), (6.0, 24.0), (0.0, 6.0)).cube(
        DarkWood,
        (21.0, 24.0),
        (6.0, 24.0),
        (0.0, 6.0),
    );
    for y in [7.0, 12.0, 17.0, 22.0] {
        k.cube(Lumber, (2.0, 26.0), (y, y + 2.0), (6.0, 8.0)).cube(
            Steel,
            (26.0, 31.0),
            (y - 0.5, y + 2.5),
            (5.5, 8.5),
        );
    }
    // Wedges that hold it where it stands.
    for y in [14.0, 74.0] {
        k.cube(DarkWood, (76.0, 90.0), (y, y + 8.0), (0.0, 4.0))
            .cube(Wood, (80.0, 90.0), (y, y + 8.0), (4.0, 7.0));
    }
    k.cube(Wood, (4.0, 27.0), (72.0, 88.0), (0.0, 9.0))
        .cube(DarkWood, (3.0, 28.0), (71.0, 89.0), (9.0, 12.0))
        .cube(Iron, (13.0, 17.0), (70.5, 89.5), (2.0, 12.5));
}

/// A coffin's outline from the head down: half its width, and from where to
/// where.
const COFFIN: [(f32, Span); 4] = [
    (5.5, (2.0, 6.0)),
    (8.5, (6.0, 14.0)),
    (7.0, (14.0, 22.0)),
    (5.5, (22.0, 30.0)),
];

/// The lid off and leaning on the side, nobody in it.
fn open_coffin(k: &mut Kit) {
    use Stuff::*;
    let (mid, thick, top) = (11.5, 1.8, 10.0);
    for (half, y) in COFFIN {
        let x = (mid - half, mid + half);
        let inside = (y.0.max(3.8), y.1.min(28.2));
        k.cube(Wood, x, y, (0.0, 2.0))
            .cube(Soot, (x.0 + thick, x.1 - thick), inside, (2.0, 2.4))
            .cube(Wood, (x.0, x.0 + thick), y, (2.0, top))
            .cube(Wood, (x.1 - thick, x.1), y, (2.0, top));
        let third = half * 0.4;
        for (i, x) in [28.0, 24.8, 21.6].into_iter().enumerate() {
            let low = third * i as f32;
            k.cube(Wood, (x, x + 3.4), y, (low, low + third));
        }
    }
    for y in [(2.0, 3.8), (28.2, 30.0)] {
        k.cube(Wood, (mid - 5.5, mid + 5.5), y, (2.0, top));
    }
}

fn shut_coffin(k: &mut Kit) {
    use Stuff::*;
    for (half, y) in COFFIN {
        k.cube(Wood, (16.0 - half, 16.0 + half), y, (0.0, 9.0))
            .cube(
                DarkWood,
                (15.0 - half, 17.0 + half),
                (y.0 - 0.8, y.1 + 0.8),
                (9.0, 11.0),
            )
            .cube(Wood, (18.0 - half, 14.0 + half), y, (11.0, 13.5));
    }
    k.cube(Brass, (12.5, 19.5), (7.5, 12.0), (13.5, 14.3)).cube(
        Brass,
        (15.0, 17.0),
        (14.5, 25.0),
        (13.5, 14.3),
    );
}

/// Shut, under a rounded lid with two straps over it and a lock in front.
fn chest(k: &mut Kit) {
    use Stuff::*;
    let (x, mid) = ((3.0, 29.0), 16.0);
    k.cube(Wood, x, (7.0, 25.0), (1.5, 9.0));
    for foot in [3.0, 25.0] {
        k.cube(DarkWood, (foot, foot + 4.0), (7.5, 24.5), (0.0, 1.5));
    }
    // The lid, a slice at a time.
    for (half, h) in [(9.6, (9.0, 11.5)), (8.0, (11.5, 13.5)), (5.0, (13.5, 15.0))] {
        k.cube(Wood, x, (mid - half, mid + half), h);
        for strap in [7.0, 21.5] {
            let y = (mid - half - 0.5, mid + half + 0.5);
            k.cube(Iron, (strap, strap + 3.5), y, (h.0, h.1 + 0.4));
        }
    }
    for strap in [7.0, 21.5] {
        k.cube(Iron, (strap, strap + 3.5), (6.4, 25.6), (1.5, 9.0));
    }
    k.cube(Brass, (13.5, 18.5), (25.0, 27.4), (6.0, 11.5)).cube(
        Soot,
        (15.3, 16.7),
        (27.4, 27.7),
        (7.2, 9.6),
    );
}

/// Tall, narrow and shut: two long doors under a cornice. Seen from
/// above, a wide one or one with a drawer looks like a sideboard.
fn wardrobe(k: &mut Kit) {
    use Stuff::*;
    for foot in [7.0, 21.5] {
        k.cube(DarkWood, (foot, foot + 3.5), (10.0, 18.5), (0.0, 1.5));
    }
    k.cube(Wood, (6.5, 25.5), (9.5, 18.5), (1.5, 27.0))
        .cube(Wood, (5.0, 27.0), (9.0, 20.5), (27.0, 29.5))
        .cube(DarkWood, (15.4, 16.6), (18.5, 18.9), (2.0, 27.0));
    for door in [7.0, 16.6] {
        k.cube(Wood, (door, door + 8.4), (18.5, 19.5), (2.5, 26.0))
            .cube(
                DarkWood,
                (door + 1.4, door + 7.0),
                (19.5, 19.8),
                (4.5, 24.0),
            )
            .cube(Wood, (door + 2.6, door + 5.8), (19.8, 20.2), (6.5, 22.0));
    }
    for knob in [13.9, 16.9] {
        k.cube(Brass, (knob, knob + 1.2), (19.5, 21.1), (11.0, 16.5));
    }
}

fn grave(k: &mut Kit) {
    use Stuff::*;
    for (half, y, high) in [
        (7.0, (8.0, 10.5), 3.0),
        (8.5, (10.5, 27.0), 2.5),
        (6.8, (10.0, 25.5), 4.5),
        (4.0, (11.5, 22.5), 6.0),
        (6.5, (27.0, 29.5), 2.0),
        (3.5, (29.5, 30.8), 1.0),
    ] {
        k.cube(Earth, (16.0 - half, 16.0 + half), y, (0.0, high));
    }
    k.cube(Stone, (6.0, 26.0), (1.5, 8.0), (0.0, 3.0))
        .cube(PaleStone, (8.0, 24.0), (2.5, 6.5), (3.0, 20.0))
        .cube(PaleStone, (10.5, 21.5), (2.5, 6.5), (20.0, 23.5));
    for h in [9.0, 12.5, 16.0] {
        k.cube(Slate, (11.0, 21.0), (6.5, 6.9), (h, h + 1.5));
    }
}

/// A round hole with a low rim of dug earth. Those in it lie wrapped, side
/// by side, then under earth, and a full one is a low mound.
fn pit(k: &mut Kit, stage: u8) {
    use Stuff::*;
    for (x, y, high) in [
        ((8.0, 24.0), (1.0, 4.0), 2.0),
        ((8.0, 24.0), (28.0, 31.0), 1.6),
        ((1.0, 4.0), (8.0, 24.0), 1.8),
        ((28.0, 31.0), (8.0, 24.0), 2.2),
        ((3.5, 8.5), (3.5, 8.5), 2.4),
        ((23.5, 28.5), (3.5, 8.5), 1.8),
        ((3.5, 8.5), (23.5, 28.5), 1.6),
        ((23.5, 28.5), (23.5, 28.5), 2.0),
    ] {
        k.cube(Earth, x, y, (0.0, high));
    }
    if stage + 1 == PIT_STAGES {
        for (x, y, high) in [
            ((4.0, 28.0), (8.0, 24.0), 2.6),
            ((8.0, 24.0), (4.0, 28.0), 2.6),
            ((7.0, 17.0), (7.0, 15.0), 3.8),
            ((14.0, 25.0), (10.0, 20.0), 4.2),
            ((8.0, 18.0), (16.0, 24.5), 3.6),
            ((17.0, 21.0), (12.0, 17.0), 5.0),
        ] {
            k.cube(Earth, x, y, (0.0, high));
        }
        k.cube(Stone, (9.0, 12.0), (20.0, 22.5), (3.6, 4.6)).cube(
            Stone,
            (22.0, 24.5),
            (7.0, 9.0),
            (2.6, 3.8),
        );
        return;
    }
    k.cube(Hollow, (4.0, 28.0), (8.0, 24.0), (0.0, 0.4)).cube(
        Hollow,
        (8.0, 24.0),
        (4.0, 28.0),
        (0.0, 0.4),
    );
    let lying: &[(f32, f32)] = match stage {
        0 => &[],
        1 => &[(7.5, 6.5)],
        _ => &[(7.5, 6.5), (9.0, 13.5), (7.0, 20.5)],
    };
    for &(x, y) in lying {
        k.cube(Sacking, (x, x + 3.5), (y + 1.0, y + 4.0), (0.4, 1.8))
            .cube(Sacking, (x + 4.0, x + 10.5), (y, y + 5.0), (0.4, 2.2))
            .cube(
                Sacking,
                (x + 10.5, x + 16.5),
                (y + 0.8, y + 4.2),
                (0.4, 1.5),
            );
    }
}

/// The rest of the furniture, its front to the south; engines and belts
/// face east.
fn furnishing(k: &mut Kit, piece: Furniture) -> Option<()> {
    use Stuff::*;
    match piece {
        Furniture::Bed => {
            k.legs(Wood, (4.0, 28.0), (1.0, 31.0), 5.0, 3.0)
                .cube(Wood, (4.0, 28.0), (2.0, 30.0), (4.0, 8.0))
                .cube(Wood, (3.0, 29.0), (0.0, 3.0), (4.0, 18.0))
                .cube(Wood, (3.0, 29.0), (28.5, 31.5), (4.0, 11.0))
                .cube(Foam, (5.0, 27.0), (3.0, 28.5), (8.0, 10.0))
                .cube(Foam, (7.0, 25.0), (4.0, 11.0), (10.0, 13.0))
                .cube(Red, (4.5, 27.5), (13.0, 28.5), (7.0, 11.5))
                .cube(Foam, (4.5, 27.5), (12.0, 15.0), (7.0, 12.0));
        }
        Furniture::Chair => {
            k.legs(Wood, (8.0, 24.0), (9.0, 25.0), 9.0, 3.0)
                .cube(Wood, (7.0, 25.0), (8.0, 26.0), (9.0, 11.5))
                .cube(Wood, (7.0, 10.0), (7.0, 10.0), (11.5, 26.0))
                .cube(Wood, (22.0, 25.0), (7.0, 10.0), (11.5, 26.0))
                .cube(Wood, (10.0, 22.0), (7.5, 9.5), (14.0, 17.0))
                .cube(Wood, (10.0, 22.0), (7.5, 9.5), (20.0, 25.0));
        }
        Furniture::Table => {
            k.legs(Wood, (3.0, 29.0), (4.0, 28.0), 12.0, 3.5).cube(
                Wood,
                (1.0, 31.0),
                (2.0, 30.0),
                (12.0, 15.0),
            );
        }
        Furniture::Well => {
            k.drum(Stone, (16.0, 17.0), 13.0, (0.0, 10.0)).drum(
                Water,
                (16.0, 17.0),
                9.5,
                (10.0, 10.2),
            );
            for x in [3.0, 26.0] {
                k.cube(DarkWood, (x, x + 3.0), (15.0, 18.0), (0.0, 26.0));
            }
            // A bucket on a rope under a little roof.
            k.cube(Log, (6.0, 26.0), (15.5, 17.5), (20.0, 22.0))
                .cube(Fat, (15.5, 16.5), (16.0, 17.0), (17.0, 20.0))
                .drum(Lumber, (16.0, 16.5), 3.5, (11.0, 17.0))
                .cube(Wood, (1.0, 31.0), (9.0, 24.0), (25.0, 27.5))
                .cube(Wood, (1.0, 31.0), (13.0, 20.0), (27.5, 30.0));
        }
        Furniture::Coffin => open_coffin(k),
        Furniture::Statue => statues::statue(k, statues::PLAIN),
        Furniture::Chest => chest(k),
        Furniture::Wardrobe => wardrobe(k),
        Furniture::CompostBin => {
            k.cube(Leather, (5.0, 27.0), (5.0, 27.0), (0.0, 9.0))
                .drum(Green, (12.0, 12.0), 5.0, (9.0, 12.0))
                .drum(Grain, (20.0, 19.0), 4.0, (9.0, 11.0))
                .cube(Red, (19.0, 22.0), (10.0, 13.0), (9.0, 11.5));
            for h in [0.0, 5.0, 10.0] {
                let h = (h, h + 3.5);
                k.cube(Wood, (3.0, 29.0), (3.0, 5.0), h)
                    .cube(Wood, (3.0, 29.0), (27.0, 29.0), h)
                    .cube(Wood, (3.0, 5.0), (5.0, 27.0), h)
                    .cube(Wood, (27.0, 29.0), (5.0, 27.0), h);
            }
        }
        Furniture::OfferingPlace => {
            k.cube(PaleStone, (3.0, 29.0), (5.0, 28.0), (0.0, 3.0))
                .cube(Wood, (8.0, 24.0), (9.0, 24.0), (3.0, 12.0))
                .cube(PaleStone, (4.0, 28.0), (6.0, 27.0), (12.0, 15.0))
                .drum(Brass, (16.0, 16.0), 6.0, (15.0, 18.5))
                .drum(Ember, (16.0, 16.0), 4.0, (18.5, 21.0))
                .cube(Ember, (14.5, 17.5), (14.5, 17.5), (21.0, 26.0));
            for x in [5.5, 24.0] {
                k.cube(Foam, (x, x + 2.5), (9.0, 11.5), (15.0, 22.0)).cube(
                    Ember,
                    (x + 0.5, x + 2.0),
                    (9.5, 11.0),
                    (22.0, 24.5),
                );
            }
        }
        Furniture::Depot => {
            k.cube(Lumber, (2.0, 16.0), (3.0, 16.0), (0.0, 12.0))
                .cube(DarkWood, (2.0, 16.0), (16.0, 16.6), (4.5, 7.5))
                .cube(Lumber, (4.0, 13.0), (4.0, 13.0), (12.0, 20.0))
                .barrel((23.0, 11.0), 7.0, 14.0, DarkWood)
                .cube(Hide, (3.0, 15.0), (19.0, 30.0), (0.0, 9.0))
                .cube(Hide, (17.0, 27.0), (20.0, 30.0), (0.0, 7.0))
                .cube(Hide, (7.0, 11.0), (22.5, 26.5), (9.0, 11.5))
                .cube(Hide, (20.0, 24.0), (23.0, 27.0), (7.0, 9.5))
                .cube(Wood, (28.0, 30.5), (1.0, 3.5), (0.0, 30.0))
                .cube(Red, (17.0, 28.0), (1.5, 3.0), (20.0, 29.0));
        }
        Furniture::Bookcase => {
            k.cube(Wood, (1.0, 31.0), (2.0, 15.0), (0.0, 30.0)).cube(
                Books,
                (3.5, 28.5),
                (15.0, 15.6),
                (2.0, 28.5),
            );
        }
        Furniture::WeaponRack => {
            for x in [2.0, 27.0] {
                k.cube(Wood, (x, x + 3.0), (8.0, 11.0), (0.0, 25.0)).cube(
                    Wood,
                    (x, x + 3.0),
                    (4.0, 20.0),
                    (0.0, 3.0),
                );
            }
            k.cube(Wood, (2.0, 30.0), (8.0, 11.0), (7.0, 10.0)).cube(
                Wood,
                (2.0, 30.0),
                (8.0, 11.0),
                (19.0, 22.0),
            );
            // A spear, a sword, a war hammer and an axe.
            let y = (11.0, 12.8);
            k.cube(Lumber, (7.0, 9.0), y, (1.0, 24.0))
                .cube(Steel, (6.0, 10.0), y, (24.0, 27.0))
                .cube(Steel, (7.2, 8.8), y, (27.0, 30.0))
                .cube(Steel, (11.5, 14.0), y, (3.0, 19.0))
                .cube(Brass, (10.2, 15.3), (11.0, 13.4), (19.0, 21.0))
                .cube(DarkWood, (12.0, 13.5), y, (21.0, 26.0))
                .cube(Lumber, (17.2, 18.6), y, (2.0, 22.0))
                .cube(Iron, (15.4, 20.4), (10.9, 14.0), (22.0, 27.0))
                .cube(Lumber, (22.6, 24.4), y, (2.0, 28.0))
                .cube(Iron, (21.4, 22.6), y, (21.0, 25.0))
                .cube(Steel, (24.4, 28.0), (10.9, 13.0), (19.0, 27.0));
        }
        Furniture::ArmorStand => {
            k.cube(Wood, (7.0, 25.0), (14.0, 18.0), (0.0, 2.5))
                .cube(Wood, (14.0, 18.0), (7.0, 25.0), (0.0, 2.5))
                .cube(Wood, (14.5, 17.5), (14.5, 17.5), (2.5, 9.0))
                .cube(Steel, (9.0, 23.0), (12.0, 20.0), (8.0, 20.0))
                .cube(Iron, (5.5, 10.0), (11.5, 20.5), (15.0, 21.0))
                .cube(Iron, (22.0, 26.5), (11.5, 20.5), (15.0, 21.0))
                .cube(Red, (12.5, 19.5), (20.0, 20.7), (6.0, 18.0))
                .cube(Steel, (12.0, 20.0), (12.0, 20.0), (21.5, 29.0))
                .cube(Soot, (13.0, 19.0), (20.0, 20.6), (24.0, 26.0))
                .cube(Red, (15.0, 17.0), (11.0, 19.0), (29.0, 30.0));
        }
        Furniture::ArcheryTarget => {
            for x in [6.0, 23.0] {
                k.cube(Wood, (x, x + 3.0), (6.0, 20.0), (0.0, 3.0)).cube(
                    Wood,
                    (x, x + 3.0),
                    (9.0, 12.0),
                    (3.0, 22.0),
                );
            }
            k.wheel(Grain, (16.0, 16.0), 13.5, (12.0, 18.0))
                .wheel(Blue, (16.0, 16.0), 10.0, (18.0, 18.6))
                .wheel(Foam, (16.0, 16.0), 7.0, (18.6, 19.2))
                .wheel(Red, (16.0, 16.0), 3.8, (19.2, 19.8))
                .cube(Lumber, (17.5, 18.7), (19.0, 28.0), (17.0, 18.2))
                .cube(Foam, (16.8, 19.4), (26.0, 29.0), (16.3, 18.9));
        }
        Furniture::Catapult => {
            for y in [5.0, 24.0] {
                k.cube(Wood, (2.0, 30.0), (y, y + 3.0), (5.0, 9.0)).cube(
                    Wood,
                    (18.0, 22.0),
                    (y, y + 3.0),
                    (9.0, 24.0),
                );
            }
            for (x, y) in [(7.0, 2.0), (25.0, 2.0), (7.0, 27.0), (25.0, 27.0)] {
                k.wheel(DarkWood, (x, 5.5), 5.5, (y, y + 3.0));
            }
            k.cube(Wood, (18.0, 22.0), (5.0, 27.0), (22.0, 25.5)).cube(
                Log,
                (22.0, 25.0),
                (8.0, 24.0),
                (6.0, 9.0),
            );
            // The arm wound back, a stone in its cup.
            for i in 0..6 {
                let (x, h) = (20.0 - 3.0 * i as f32, 9.0 + 2.5 * i as f32);
                k.cube(Lumber, (x - 3.0, x), (14.5, 17.5), (h, h + 3.5));
            }
            k.cube(Iron, (1.0, 8.0), (12.0, 20.0), (22.0, 25.0)).cube(
                PaleStone,
                (2.0, 7.0),
                (13.5, 18.5),
                (25.0, 29.5),
            );
        }
        Furniture::Axle => {
            k.cube(Wood, (0.0, 32.0), (14.0, 18.0), (11.0, 15.0));
            for x in [5.0, 24.0] {
                k.cube(Iron, (x, x + 3.0), (11.0, 21.0), (0.0, 3.0))
                    .cube(Iron, (x, x + 3.0), (13.0, 19.0), (3.0, 11.0))
                    .cube(Brass, (x, x + 3.0), (12.5, 19.5), (11.0, 16.5));
            }
        }
        Furniture::Gear => {
            // A flat gear turning an upright one.
            k.drum(Iron, (16.0, 18.0), 3.0, (0.0, 15.0)).drum(
                Brass,
                (16.0, 18.0),
                10.0,
                (8.0, 12.0),
            );
            for i in 0..10 {
                let a = (i as f32 + 0.5) * std::f32::consts::TAU / 10.0;
                let (x, y) = (16.0 + a.cos() * 11.0, 18.0 + a.sin() * 11.0);
                k.cube(Brass, (x - 1.6, x + 1.6), (y - 1.6, y + 1.6), (8.0, 12.0));
            }
            k.wheel(Brass, (16.0, 19.0), 8.5, (3.0, 6.5))
                .teeth(Brass, (16.0, 19.0), 9.4, 1.5, (3.0, 6.5))
                .wheel(Iron, (16.0, 19.0), 2.5, (1.0, 9.0));
        }
        Furniture::WaterWheel => {
            // A rim on spokes, a paddle at each.
            for i in 0..24 {
                let a = i as f32 * std::f32::consts::TAU / 24.0;
                let (x, h) = (16.0 + a.cos() * 10.0, 15.0 + a.sin() * 10.0);
                for y in [10.0, 20.0] {
                    k.cube(
                        DarkWood,
                        (x - 1.6, x + 1.6),
                        (y, y + 2.0),
                        (h - 1.6, h + 1.6),
                    );
                }
            }
            for y in [10.3, 20.3] {
                k.cube(Lumber, (6.0, 26.0), (y, y + 1.4), (14.0, 16.0))
                    .cube(Lumber, (15.0, 17.0), (y, y + 1.4), (5.0, 25.0));
            }
            k.teeth(Wood, (16.0, 15.0), 12.3, 1.7, (8.0, 24.0)).wheel(
                Iron,
                (16.0, 15.0),
                2.5,
                (5.0, 27.0),
            );
            for y in [4.0, 25.0] {
                k.cube(Wood, (13.5, 18.5), (y, y + 3.0), (0.0, 13.0)).cube(
                    Wood,
                    (8.0, 24.0),
                    (y, y + 3.0),
                    (0.0, 2.5),
                );
            }
        }
        Furniture::Windmill => {
            k.cube(PaleStone, (8.0, 24.0), (3.0, 17.0), (0.0, 8.0))
                .cube(PaleStone, (9.5, 22.5), (4.5, 15.5), (8.0, 19.0))
                .cube(DarkWood, (8.0, 24.0), (3.0, 17.0), (19.0, 22.0))
                .cube(DarkWood, (11.0, 21.0), (5.5, 14.5), (22.0, 25.0))
                .cube(Soot, (13.5, 18.5), (17.0, 17.5), (0.0, 7.0));
            // Four sails on their spars.
            let (spar, sail) = ((21.0, 22.5), (20.6, 21.6));
            k.cube(Iron, (14.0, 18.0), (15.5, 23.5), (13.0, 17.0))
                .cube(Wood, (15.2, 16.8), spar, (0.5, 29.5))
                .cube(Wood, (1.0, 31.0), spar, (14.2, 15.8))
                .cube(Foam, (16.8, 23.0), sail, (18.5, 29.5))
                .cube(Foam, (19.5, 31.0), sail, (8.0, 14.2))
                .cube(Foam, (9.0, 15.2), sail, (0.5, 11.5))
                .cube(Foam, (1.0, 12.5), sail, (15.8, 22.0));
        }
        Furniture::Treadmill => {
            k.cube(Wood, (1.0, 31.0), (5.0, 27.0), (0.0, 4.0)).cube(
                Leather,
                (2.0, 30.0),
                (8.0, 24.0),
                (4.0, 6.0),
            );
            for i in 0..7 {
                let x = 2.5 + 4.0 * i as f32;
                k.cube(Lumber, (x, x + 1.8), (8.0, 24.0), (6.0, 7.0));
            }
            for y in [5.0, 24.5] {
                for x in [2.0, 27.5] {
                    k.cube(Wood, (x, x + 2.5), (y, y + 2.5), (4.0, 20.0));
                }
                k.cube(Wood, (1.0, 31.0), (y, y + 2.5), (18.0, 21.0));
            }
        }
        Furniture::Motor => {
            k.cube(DarkWood, (2.0, 30.0), (6.5, 25.5), (0.0, 2.5))
                .cube(Iron, (5.0, 23.0), (7.0, 25.0), (2.5, 15.0))
                .cube(Brass, (8.0, 20.0), (10.0, 22.0), (15.0, 17.0))
                .wheel_x(Brass, (16.0, 9.5), 6.5, (23.0, 26.0))
                .cube(Steel, (26.0, 31.0), (14.5, 17.5), (8.0, 11.0));
            for x in [8.0, 12.5, 17.0] {
                k.cube(Brass, (x, x + 2.0), (25.0, 26.0), (4.0, 13.0));
            }
        }
        Furniture::Pump => {
            // A hand pump over a full basin.
            k.cube(Stone, (5.0, 27.0), (4.0, 30.0), (0.0, 2.0))
                .drum(Iron, (16.0, 10.0), 4.5, (2.0, 21.0))
                .drum(Brass, (16.0, 10.0), 5.5, (19.0, 22.5))
                .cube(Steel, (15.2, 16.8), (9.2, 10.8), (22.5, 28.0))
                .cube(Wood, (3.0, 17.5), (9.0, 11.0), (26.5, 29.0))
                .cube(Iron, (14.0, 18.0), (14.0, 24.0), (14.0, 17.5))
                .cube(Water, (14.8, 17.2), (22.0, 24.0), (6.0, 14.0))
                .drum(Staves, (16.0, 23.0), 6.5, (2.0, 7.0))
                .drum(Water, (16.0, 23.0), 4.8, (7.0, 7.3));
        }
        Furniture::ScrewPump => {
            // A screw climbing in its trough, turned from the top.
            for i in 0..8 {
                let (y, h) = (30.0 - 3.2 * i as f32, 1.0 + 2.6 * i as f32);
                let (stuff, x) = if i % 2 == 0 {
                    (Brass, (9.5, 22.5))
                } else {
                    (Iron, (12.0, 20.0))
                };
                k.cube(stuff, x, (y - 3.2, y), (h, h + 7.0))
                    .cube(
                        Wood,
                        (6.0, 9.0),
                        (y - 3.2, y),
                        ((h - 2.0).max(0.0), h + 3.5),
                    )
                    .cube(
                        Wood,
                        (23.0, 26.0),
                        (y - 3.2, y),
                        ((h - 2.0).max(0.0), h + 3.5),
                    );
            }
            k.cube(Wood, (6.0, 9.0), (2.0, 5.0), (0.0, 20.0))
                .cube(Wood, (23.0, 26.0), (2.0, 5.0), (0.0, 20.0))
                .cube(Steel, (15.0, 17.0), (1.0, 5.0), (22.0, 24.0))
                .cube(Steel, (15.0, 17.0), (1.0, 3.0), (24.0, 29.0))
                .cube(Water, (11.0, 21.0), (28.0, 32.0), (0.0, 1.0));
        }
        Furniture::Cistern => {
            k.cube(Stone, (2.0, 30.0), (2.0, 30.0), (0.0, 3.0))
                .cube(Wood, (3.0, 29.0), (3.0, 29.0), (3.0, 18.0))
                .cube(Iron, (2.5, 29.5), (2.5, 29.5), (5.0, 7.0))
                .cube(Iron, (2.5, 29.5), (2.5, 29.5), (14.0, 16.0))
                .cube(Water, (6.0, 26.0), (6.0, 26.0), (18.0, 18.3))
                .cube(Brass, (14.5, 17.5), (29.0, 32.0), (8.0, 11.0));
        }
        Furniture::Bellows => {
            k.cube(Wood, (3.0, 25.0), (6.0, 26.0), (0.0, 3.0))
                .cube(Leather, (5.0, 23.0), (8.0, 24.0), (3.0, 7.0))
                .cube(DarkWood, (4.0, 24.0), (7.0, 25.0), (7.0, 8.5))
                .cube(Leather, (5.0, 23.0), (8.0, 24.0), (8.5, 12.5))
                .cube(Wood, (3.0, 25.0), (6.0, 26.0), (12.5, 15.5))
                .cube(Brass, (25.0, 32.0), (14.0, 18.0), (3.0, 7.0))
                .cube(Lumber, (0.0, 12.0), (14.5, 17.5), (15.5, 18.0))
                .drum(PaleStone, (17.0, 16.0), 4.0, (15.5, 20.0));
        }
        Furniture::Belt(_) => {
            k.cube(Leather, (0.0, 32.0), (8.0, 24.0), (3.0, 5.0));
            for y in [5.0, 24.0] {
                k.cube(Wood, (0.0, 32.0), (y, y + 3.0), (0.0, 7.0));
            }
            for x in [2.0, 10.0, 18.0, 26.0] {
                k.cube(Iron, (x, x + 2.0), (8.0, 24.0), (5.0, 5.6));
            }
            // An arrow the way it runs.
            k.cube(Brass, (5.0, 17.0), (13.5, 18.5), (5.0, 6.2));
            for i in 0..5 {
                let (x, half) = (17.0 + 2.2 * i as f32, 7.5 - 1.6 * i as f32);
                let y = (16.0 - half, 16.0 + half);
                k.cube(Brass, (x, x + 2.2), y, (5.0, 6.2));
            }
        }
        Furniture::Chute => {
            k.cube(Soot, (8.0, 24.0), (8.0, 24.0), (0.0, 1.0));
            for (a, b, h) in [(3.0, 5.5, 10.0), (5.5, 8.0, 7.0)] {
                let (c, d) = (32.0 - b, 32.0 - a);
                k.cube(Iron, (a, d), (a, b), (0.0, h))
                    .cube(Iron, (a, d), (c, d), (0.0, h))
                    .cube(Iron, (a, b), (b, c), (0.0, h))
                    .cube(Iron, (c, d), (b, c), (0.0, h));
            }
        }
        Furniture::Lift => {
            k.cube(Wood, (3.0, 29.0), (3.0, 29.0), (1.0, 4.0));
            for (x, y) in [(1.0, 1.0), (28.0, 1.0), (1.0, 28.0), (28.0, 28.0)] {
                k.cube(Iron, (x, x + 3.0), (y, y + 3.0), (0.0, 30.0));
            }
            k.cube(Iron, (4.0, 28.0), (1.0, 4.0), (26.0, 30.0))
                .cube(Iron, (4.0, 28.0), (1.0, 2.5), (4.0, 7.0))
                .cube(Brass, (14.5, 17.5), (2.0, 4.0), (8.0, 17.0))
                .cube(Brass, (10.0, 22.0), (2.0, 4.0), (15.0, 17.5))
                .cube(Brass, (12.5, 19.5), (2.0, 4.0), (17.5, 20.0))
                .cube(Brass, (14.5, 17.5), (2.0, 4.0), (20.0, 22.5));
        }
        Furniture::Track | Furniture::MotorTrack | Furniture::TrackStop => {
            for y in [2.5, 10.5, 18.5, 26.5] {
                k.cube(Wood, (5.0, 27.0), (y, y + 3.0), (0.0, 1.5));
            }
            for x in [8.0, 21.5] {
                k.cube(Steel, (x, x + 2.5), (0.0, 32.0), (1.5, 4.0));
            }
            if piece == Furniture::MotorTrack {
                k.cube(Brass, (14.0, 18.0), (0.0, 32.0), (1.5, 3.0));
            }
            if piece == Furniture::TrackStop {
                for x in [4.0, 25.0] {
                    k.cube(Wood, (x, x + 3.0), (13.0, 18.0), (0.0, 12.0));
                }
                k.cube(Red, (4.0, 28.0), (12.0, 15.0), (8.0, 12.0));
            }
        }
        Furniture::Workshop(_) | Furniture::Ballista | Furniture::Annex => return None,
    }
    Some(())
}

/// A mechanism between walls to its east and west.
fn mechanism(k: &mut Kit, kind: MechKind, on: bool) -> Option<()> {
    use Stuff::*;
    match kind {
        MechKind::Door => {
            for x in [0.0, 28.5] {
                k.cube(DarkWood, (x, x + 3.5), (11.0, 21.0), (0.0, 30.0));
            }
            k.cube(DarkWood, (3.5, 28.5), (11.0, 21.0), (27.0, 30.0))
                .cube(Wood, (3.5, 28.5), (14.5, 17.5), (0.5, 27.0));
            for h in [5.0, 19.5] {
                k.cube(Iron, (3.5, 21.0), (13.9, 18.1), (h, h + 2.0));
            }
            if on {
                k.cube(Iron, (3.5, 28.5), (12.7, 19.3), (11.5, 14.5)).cube(
                    Red,
                    (13.0, 19.0),
                    (12.2, 19.8),
                    (10.0, 16.0),
                );
            } else {
                k.cube(Brass, (23.5, 26.0), (13.0, 19.0), (12.0, 14.5));
            }
        }
        MechKind::Floodgate => {
            for x in [0.0, 27.0] {
                k.cube(Iron, (x, x + 5.0), (8.0, 24.0), (0.0, 22.0));
            }
            k.cube(Iron, (0.0, 32.0), (10.0, 22.0), (22.0, 25.0));
            // Boards across, hung from two screws and raised by the wheel.
            let foot = if on { 0.0 } else { 14.0 };
            let boards = if on { 3 } else { 1 };
            for i in 0..boards {
                let h = foot + 7.3 * i as f32;
                k.cube(Wood, (5.0, 27.0), (13.0, 19.0), (h, h + 6.6));
            }
            for x in [9.0, 21.0] {
                let top = if on { 26.0 } else { 30.0 };
                k.cube(Steel, (x, x + 2.0), (12.5, 19.5), (foot, 22.0))
                    .cube(Steel, (x, x + 2.0), (15.0, 17.0), (25.0, top));
            }
            k.cube(Iron, (15.0, 17.0), (15.0, 17.0), (25.0, 27.0)).drum(
                Brass,
                (16.0, 16.0),
                4.5,
                (27.0, 28.5),
            );
        }
        MechKind::Grate => {
            for h in [0.0, 27.0] {
                k.cube(Iron, (0.0, 32.0), (14.0, 18.0), (h, h + 3.0));
            }
            let foot = if on { 3.0 } else { 21.0 };
            for i in 0..6 {
                let x = 1.5 + 5.4 * i as f32;
                k.cube(Steel, (x, x + 2.0), (15.0, 17.0), (foot, 27.0));
            }
        }
        MechKind::Lever => {
            k.cube(Iron, (8.0, 24.0), (11.0, 21.0), (0.0, 3.0)).cube(
                Soot,
                (10.0, 22.0),
                (14.5, 17.5),
                (3.0, 3.4),
            );
            for i in 0..6 {
                let (x, h) = (15.0 + 1.3 * i as f32, 3.0 + 2.8 * i as f32);
                let x = if on { 30.0 - x } else { x };
                k.cube(Steel, (x, x + 2.0), (15.0, 17.0), (h, h + 2.8));
            }
            let x = if on { 5.0 } else { 21.5 };
            k.cube(Red, (x, x + 5.0), (13.5, 18.5), (19.0, 24.0));
        }
        _ => return None,
    }
    Some(())
}

/// What a line of sight meets.
#[derive(Clone, Copy)]
struct Hit {
    cube: usize,
    /// The face met: across x, y or up.
    axis: usize,
    at: [f32; 3],
    /// How near the eye.
    near: f32,
}

/// Where a line along `-d` at `o` first meets box number `i`.
fn cast(c: &Cube, i: usize, o: [f32; 3], d: [f32; 3]) -> Option<Hit> {
    let (mut from, mut to, mut axis) = (f32::MIN, f32::MAX, 2);
    for k in 0..3 {
        if d[k] == 0.0 {
            if o[k] < c.lo[k] || o[k] >= c.hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((c.lo[k] - o[k]) / d[k], (c.hi[k] - o[k]) / d[k]);
        from = from.max(a.min(b));
        if a.max(b) < to {
            (to, axis) = (a.max(b), k);
        }
    }
    (from < to).then(|| Hit {
        cube: i,
        axis,
        at: [0, 1, 2].map(|k| o[k] + to * d[k]),
        near: to,
    })
}

/// A drawn pixel and whether a piece of the outline passes through it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dot {
    pub c: Rgb,
    pub edge: bool,
}

/// How one tile's picture looks at the shape.
struct Lens<'a> {
    cubes: &'a [Cube],
    /// Toward the eye.
    eye: [f32; 3],
    /// Toward the light.
    sun: [f32; 3],
    /// Light on faces across x, y and up.
    shade: [f32; 3],
    /// How the shape was turned, and how big it was before.
    turned: (u8, (f32, f32)),
    made: MaterialId,
}

impl Lens<'_> {
    /// Draws the pixels whose lines of sight start where `start` says, for
    /// those `mine` keeps. `spot` says where in the picture a corner shows.
    fn draw(
        &self,
        (w, h): (i32, i32),
        start: impl Fn(i32, i32) -> [f32; 3],
        spot: impl Fn([f32; 3]) -> (f32, f32),
        mine: impl Fn(&Hit) -> bool,
    ) -> Vec<Option<Dot>> {
        let wide = w + 2;
        let slot = |x: i32, y: i32| ((y + 1) * wide + x + 1) as usize;
        let mut hits: Vec<Option<Hit>> = vec![None; (wide * (h + 2)) as usize];
        for (i, c) in self.cubes.iter().enumerate() {
            let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
            for corner in 0..8 {
                let end = |k: usize| {
                    if corner >> k & 1 == 0 {
                        c.lo[k]
                    } else {
                        c.hi[k]
                    }
                };
                let (x, y) = spot([0, 1, 2].map(end));
                lo = (lo.0.min(x), lo.1.min(y));
                hi = (hi.0.max(x), hi.1.max(y));
            }
            let span = |lo: f32, hi: f32, most: i32| {
                (lo.floor() as i32 - 1).max(-1)..(hi.ceil() as i32 + 1).min(most + 1)
            };
            for y in span(lo.1, hi.1, h) {
                for x in span(lo.0, hi.0, w) {
                    let best = &mut hits[slot(x, y)];
                    if let Some(hit) = cast(c, i, start(x, y), self.eye)
                        && best.is_none_or(|b| hit.near > b.near)
                    {
                        *best = Some(hit);
                    }
                }
            }
        }
        let hit = |x: i32, y: i32| hits[slot(x, y)];
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let here = hit(x, y)?;
                if !mine(&here) {
                    return None;
                }
                // The line round whatever stands clear of what is behind.
                let edge =
                    [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .into_iter()
                        .any(|(dx, dy)| match hit(x + dx, y + dy) {
                            None => true,
                            Some(next) => here.near - next.near > 3.0,
                        });
                Some(Dot {
                    c: self.colour(&here, edge),
                    edge,
                })
            })
            .collect()
    }

    fn colour(&self, hit: &Hit, edge: bool) -> Rgb {
        let cube = self.cubes[hit.cube];
        let (rot, whole) = self.turned;
        let still = if rot % 2 == 0 {
            whole
        } else {
            (whole.1, whole.0)
        };
        let back = turn(4 - rot, still, (hit.at[0], hit.at[1]));
        let plain = cube.turned(4 - rot, still);
        let axis = match hit.axis {
            2 => 2,
            k => (k + usize::from(rot)) % 2,
        };
        let (stuff, u, v) = plain.texel(axis, [back.0, back.1, hit.at[2]]);
        let c = stuff.pixel(
            cube.of.unwrap_or(self.made),
            u.floor() as i32,
            v.floor() as i32,
        );
        if stuff.glows() {
            return c;
        }
        let mut light = self.shade[hit.axis];
        if !cube.round && hit.axis == 2 {
            // A lit rim along the edges of what faces the eye.
            let rim = (0..2).any(|k| {
                let wide = cube.hi[k] - cube.lo[k];
                wide > 5.0 && cube.hi[k] - hit.at[k] < 1.0
            });
            light *= if rim { 1.16 } else { 1.0 };
        }
        let lifted = [0, 1, 2].map(|k| hit.at[k] + if k == hit.axis { 0.1 } else { 0.0 });
        if cast_any(self.cubes, lifted, self.sun, hit.cube) {
            light *= 0.72;
        }
        if edge {
            light *= if stuff.carved() { 0.42 } else { 0.62 };
        }
        scale(c, light)
    }
}

/// Whether anything but `own` stands between `o` and the light.
fn cast_any(cubes: &[Cube], o: [f32; 3], d: [f32; 3], own: usize) -> bool {
    cubes.iter().enumerate().any(|(i, c)| {
        let (mut from, mut to) = (0.0f32, f32::MAX);
        for k in 0..3 {
            let (a, b) = ((c.lo[k] - o[k]) / d[k], (c.hi[k] - o[k]) / d[k]);
            from = from.max(a.min(b));
            to = to.min(a.max(b));
        }
        i != own && from < to
    })
}

/// How far up the picture a unit of height lifts a thing in the fort view.
const TILT: f32 = 0.5;
/// The same for a statue, which is seen more from the front.
const STATUE_TILT: f32 = 0.8;

/// `part` from above and a little to the south, `px` square.
pub fn from_above(part: Part, made: MaterialId) -> Option<Vec<Option<Dot>>> {
    let cubes = part.cubes()?;
    let whole = size(part.whole);
    let tilt = match part.whole {
        Thing::Statue(_) | Thing::Piece(Furniture::Statue) => STATUE_TILT,
        _ => TILT,
    };
    let tall = cubes.iter().map(|c| c.hi[2]).fold(0.0, f32::max) * tilt;
    let squeeze = (whole.1 - tall) / whole.1;
    let (left, top) = part.corner();
    let lens = Lens {
        cubes: &cubes,
        eye: [0.0, tilt / squeeze, 1.0],
        sun: [-0.5, 0.35, 1.0],
        shade: [0.7, 0.74, 1.0],
        turned: (0, whole),
        made,
    };
    let start = |x: i32, y: i32| {
        let (x, y) = (x as f32 + 0.5 + left, y as f32 + 0.5 + top);
        [x, (y - tall) / squeeze, 0.0]
    };
    let spot = |p: [f32; 3]| (p[0] - left, p[1] * squeeze + tall - p[2] * tilt - top);
    let tile = UNIT as i32;
    Some(lens.draw((tile, tile), start, spot, |_| true))
}

/// What iso shows of `part` after the quarter turn `rot`, `w` by `h`
/// pixels with the middle of its tile's floor at `(w / 2, foot)`.
pub fn from_corner(
    part: Part,
    made: MaterialId,
    rot: u8,
    (w, h): (i32, i32),
    foot: i32,
) -> Option<Vec<Option<Dot>>> {
    let plain = part.cubes()?;
    let whole = size(part.whole);
    let cubes: Vec<Cube> = plain.iter().map(|c| c.turned(rot, whole)).collect();
    let (x, y) = part.corner();
    let half = UNIT / 2.0;
    let (cx, cy) = turn(rot, whole, (x + half, y + half));
    let lens = Lens {
        cubes: &cubes,
        eye: [1.0; 3],
        sun: [-0.7, 0.3, 1.0],
        shade: [0.6, 0.78, 1.0],
        turned: (rot, whole),
        made,
    };
    let start = |x: i32, y: i32| {
        let (dx, dy) = ((x - w / 2) as f32 + 0.5, (y - foot) as f32 + 0.5);
        [cx + dy + dx / 2.0, cy + dy - dx / 2.0, 0.0]
    };
    let spot = |p: [f32; 3]| {
        let (x, y) = (p[0] - p[2] - cx, p[1] - p[2] - cy);
        (x - y + (w / 2) as f32, (x + y) / 2.0 + foot as f32)
    };
    // Each pixel belongs to the tile its surface stands on, a hair inside.
    let mine = |hit: &Hit| {
        let at = |k: usize| hit.at[k] - if k == hit.axis { 0.01 } else { 0.0 };
        (at(0) - cx).abs() <= half && (at(1) - cy).abs() <= half
    };
    Some(lens.draw((w, h), start, spot, mine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::material;
    use std::collections::{BTreeMap, BTreeSet};

    const MECHS: [MechKind; 4] = [
        MechKind::Door,
        MechKind::Floodgate,
        MechKind::Grate,
        MechKind::Lever,
    ];

    fn lone(kind: ItemKind) -> ItemLook {
        ItemLook {
            kind,
            material: material::WOOD,
            quality: sim::Quality::Plain,
            below: [None; 2],
            more: false,
            gem: None,
        }
    }

    fn shaped() -> Vec<Thing> {
        let pieces = WorkshopKind::ALL
            .into_iter()
            .map(Furniture::Workshop)
            .chain([Furniture::Ballista])
            .chain(super::super::yard::MACHINES)
            .chain(super::super::yard::HALL)
            .collect::<BTreeSet<_>>();
        let mechs = MECHS.into_iter().map(|kind| Thing::Mech(kind, true));
        pieces
            .into_iter()
            .map(Thing::Piece)
            .chain(mechs)
            .chain([Thing::Barrel, Thing::Grave, Thing::Coffin])
            .chain((0..PIT_STAGES).map(Thing::Pit))
            .chain([Thing::Bin(BinLook::empty(StoreBin::Box))])
            .chain([Thing::LaidStatue])
            .collect()
    }

    fn parts(whole: Thing) -> Vec<Part> {
        match whole {
            Thing::Piece(piece) => {
                let tiles = Part::of(piece, Pos::new(8, 8, 0));
                tiles.map(|(_, p)| p).collect()
            }
            Thing::Mech(kind, on) => vec![Part::mech(kind, on, false).unwrap()],
            Thing::Barrel => Part::item(lone(ItemKind::Barrel)).into_iter().collect(),
            Thing::Bin(_) => Part::item(lone(ItemKind::Box)).into_iter().collect(),
            Thing::LaidStatue => Part::item(lone(ItemKind::Statue)).into_iter().collect(),
            Thing::Statue(shows) => vec![Part::statue(shows)],
            Thing::Grave => vec![Part::grave(false)],
            Thing::Coffin => vec![Part::grave(true)],
            Thing::Pit(_) => vec![Part {
                whole,
                ..Part::grave(false)
            }],
            Thing::Cold(kind) => parts(Thing::Piece(Furniture::Workshop(kind)))
                .into_iter()
                .map(|part| Part { whole, ..part })
                .collect(),
        }
    }

    #[test]
    fn a_magma_bench_glows_till_it_has_gone_cold() {
        for kind in [WorkshopKind::MagmaForge, WorkshopKind::MagmaSmelter] {
            let lit = parts(Thing::Piece(Furniture::Workshop(kind)));
            let cold = parts(Thing::Cold(kind));
            assert_eq!(lit.len(), cold.len());
            let glows = |part: Part| part.cubes().unwrap().iter().any(|c| c.stuff.glows());
            assert!(lit.iter().all(|&p| glows(p)), "{kind:?}");
            assert!(!cold.iter().any(|&p| glows(p)), "{kind:?}");
            let bright = |parts: &[Part]| {
                let dots = parts
                    .iter()
                    .flat_map(|&p| from_above(p, material::STONE).unwrap());
                dots.flatten()
                    .filter(|d| d.c[0] > 210 && d.c[2] < 140)
                    .count()
            };
            assert!(bright(&lit) > 300, "{kind:?}: {}", bright(&lit));
            assert_eq!(bright(&cold), 0, "{kind:?}");
        }
    }

    fn corner(part: Part, rot: u8) -> Vec<Option<Dot>> {
        from_corner(part, material::WOOD, rot, (64, 64), 47).unwrap()
    }

    /// The lines of a whole piece and where it stands clear, by pixel.
    fn outline(piece: Thing, look: impl Fn(Part) -> Vec<Option<Dot>>) -> BTreeSet<(u8, u8, usize)> {
        let lines = |part: Part| {
            let dots = look(part).into_iter().enumerate();
            dots.filter(|(_, dot)| dot.is_some_and(|d| d.edge))
                .map(move |(i, _)| (part.x, part.y, i))
                .collect::<Vec<_>>()
        };
        parts(piece).into_iter().flat_map(lines).collect()
    }

    /// Tracks are all two rails, and told apart by what lies between.
    fn track(thing: Thing) -> bool {
        use Furniture::*;
        matches!(thing, Thing::Piece(Track | MotorTrack | TrackStop))
    }

    /// Looks the same from the far side.
    fn even(thing: Thing) -> bool {
        use Furniture::*;
        track(thing)
            || matches!(
                thing,
                Thing::Piece(Table | Axle | Chute | Treadmill | WaterWheel)
                    | Thing::Mech(MechKind::Grate | MechKind::Floodgate, _)
            )
    }

    #[test]
    fn no_two_pieces_share_an_outline_from_above_or_from_a_corner() {
        let top = |f| outline(f, |p| from_above(p, material::WOOD).unwrap());
        let iso = |f| outline(f, |p| corner(p, 0));
        let seen: Vec<_> = shaped().into_iter().map(|f| (f, top(f), iso(f))).collect();
        for (i, a) in seen.iter().enumerate() {
            for b in &seen[i + 1..] {
                // Pits are told apart by what lies in them.
                let pits = matches!((a.0, b.0), (Thing::Pit(_), Thing::Pit(_)));
                if track(a.0) && track(b.0) || pits {
                    continue;
                }
                for (x, y) in [(&a.1, &b.1), (&a.2, &b.2)] {
                    let same = x.intersection(y).count();
                    let all = x.len().max(y.len());
                    assert!(same * 2 < all, "{:?} and {:?}: {same} of {all}", a.0, b.0);
                }
            }
        }
    }

    #[test]
    fn a_pit_looks_different_as_it_fills() {
        let pit = |stage| parts(Thing::Pit(stage))[0];
        for a in 0..PIT_STAGES {
            for b in a + 1..PIT_STAGES {
                let top = |n| from_above(pit(n), material::WOOD).unwrap();
                assert_ne!(top(a), top(b), "{a} {b}");
                assert_ne!(corner(pit(a), 0), corner(pit(b), 0), "{a} {b}");
            }
        }
    }

    fn every_statue() -> Vec<Thing> {
        statues::every().into_iter().map(Thing::Statue).collect()
    }

    #[test]
    fn no_two_statues_look_alike_in_any_view() {
        let made = material::MARBLE;
        let mut flat = BTreeMap::new();
        let mut iso = BTreeMap::new();
        for thing in every_statue() {
            let part = parts(thing)[0];
            let dots = |d: Vec<Option<Dot>>| format!("{d:?}");
            let top = dots(from_above(part, made).unwrap());
            let side = dots(from_corner(part, made, 0, (64, 64), 47).unwrap());
            for (seen, look) in [(&mut flat, top), (&mut iso, side)] {
                if let Some(other) = seen.insert(look, thing) {
                    panic!("{thing:?} looks like {other:?}");
                }
            }
        }
    }

    #[test]
    fn a_statue_has_the_colour_of_what_it_is_made_of() {
        let part = Part::statue(statues::PLAIN);
        let colours: BTreeSet<_> = [
            material::STONE,
            material::MARBLE,
            material::COPPER_BAR,
            material::SILVER,
            material::GOLD,
            material::SYLUVEL,
        ]
        .map(|made| {
            let dots = from_above(part, made).unwrap();
            let sum = |k: usize| dots.iter().flatten().map(|d| u32::from(d.c[k])).sum();
            [sum(0), sum(1), sum(2)]
        })
        .into_iter()
        .collect::<BTreeSet<[u32; 3]>>();
        assert_eq!(colours.len(), 6);
    }

    #[test]
    fn every_tile_of_a_footprint_shows_something_from_every_side() {
        for part in shaped().into_iter().flat_map(parts) {
            let drawn = |dots: Vec<Option<Dot>>| dots.iter().flatten().count();
            let top = drawn(from_above(part, material::WOOD).unwrap());
            assert!(top > 100, "{part:?} from above: {top}");
            for rot in 0..4 {
                let n = drawn(corner(part, rot));
                assert!(n > 100, "{part:?} turned {rot}: {n}");
            }
        }
    }

    #[test]
    fn a_shape_stays_over_its_own_floor_and_under_the_next_level() {
        for whole in shaped().into_iter().chain(every_statue()) {
            let (wide, deep) = size(whole);
            // Only a square one turns.
            for facing in 0..if wide == deep { 4 } else { 1 } {
                let part = Part {
                    facing,
                    ..parts(whole)[0]
                };
                for c in part.cubes().unwrap() {
                    let [x, y, h] = [0, 1, 2].map(|k| (c.lo[k], c.hi[k]));
                    assert!(x.0 < x.1 && y.0 < y.1 && h.0 < h.1, "{whole:?} {c:?}");
                    assert!(x.0 >= 0.0 && x.1 <= wide, "{whole:?} {c:?}");
                    assert!(y.0 >= 0.0 && y.1 <= deep, "{whole:?} {c:?}");
                    assert!(h.0 >= 0.0 && h.1 <= TALL, "{whole:?} {c:?}");
                }
            }
        }
    }

    #[test]
    fn a_gem_shows_on_each_piece_and_stays_over_its_floor() {
        use Furniture::{Bed, Chair, Coffin, Table};
        let pieces = [Bed, Chair, Coffin, Table].map(Thing::Piece);
        let others = [Thing::Coffin, Thing::LaidStatue];
        let all = pieces.into_iter().chain(others).chain(every_statue());
        for whole in all {
            let turns = if matches!(whole, Thing::Statue(_)) {
                1
            } else {
                4
            };
            for facing in 0..turns {
                let bare = Part {
                    facing,
                    ..parts(whole)[0]
                };
                let set = Part {
                    gem: Some(material::cut_of(material::RUBY, 1)),
                    ..bare
                };
                for c in set.cubes().unwrap() {
                    let most = [UNIT, UNIT, TALL];
                    let inside = (0..3).all(|k| c.lo[k] >= 0.0 && c.hi[k] <= most[k]);
                    assert!(inside, "{whole:?} {c:?}");
                }
                let drawn = |p| from_above(p, material::WOOD).unwrap();
                assert!(drawn(set) != drawn(bare), "{whole:?} from above");
                let other = Part {
                    gem: Some(material::cut_of(material::SAPPHIRE, 1)),
                    ..bare
                };
                assert!(drawn(set) != drawn(other), "{whole:?} by its gem");
                assert!(corner(set, 0) != corner(bare, 0), "{whole:?} in iso");
            }
        }
    }

    #[test]
    fn iso_shows_nothing_cut_off_at_the_edge_of_a_picture() {
        let all = shaped().into_iter().chain(every_statue());
        for part in all.flat_map(parts) {
            for rot in 0..4 {
                let dots = corner(part, rot);
                assert!(dots[..64].iter().all(Option::is_none), "{part:?}");
                assert!(dots[63 * 64..].iter().all(Option::is_none), "{part:?}");
            }
        }
    }

    #[test]
    fn each_quarter_turn_shows_another_side() {
        for whole in shaped().into_iter().filter(|&t| !even(t)) {
            let looks = [0, 1, 2, 3].map(|rot| {
                let n = size(whole).0 as i32 / 32;
                let at = |x: i32, y: i32| {
                    let of = |p: &Part| {
                        let half = UNIT / 2.0;
                        let (a, b) = p.corner();
                        let (a, b) = turn(rot, size(whole), (a + half, b + half));
                        ((a / UNIT) as i32, (b / UNIT) as i32) == (x, y)
                    };
                    let part = parts(whole).into_iter().find(of)?;
                    Some(corner(part, rot))
                };
                (0..n * n).map(|i| at(i % n, i / n)).collect::<Vec<_>>()
            });
            for i in 0..4 {
                for j in i + 1..4 {
                    assert!(looks[i] != looks[j], "{whole:?} turned {i} and {j}");
                }
            }
        }
    }

    #[test]
    fn wood_takes_the_colour_of_what_it_was_built_from() {
        let wooden = |&f: &Thing| cubes(f).unwrap().iter().any(|c| c.stuff.dyed());
        let pieces: Vec<_> = shaped().into_iter().filter(wooden).collect();
        assert!(pieces.len() > 12, "{pieces:?}");
        for whole in pieces {
            let look = |made| {
                let all = parts(whole).into_iter();
                all.map(|p| from_above(p, made).unwrap())
                    .collect::<Vec<_>>()
            };
            assert!(look(material::OAK) != look(material::BIRCH), "{whole:?}");
        }
    }

    #[test]
    fn a_door_turns_with_its_walls_and_shows_whether_it_is_locked() {
        for kind in MECHS {
            let look = |on, along| corner(Part::mech(kind, on, along).unwrap(), 0);
            assert!(look(true, false) != look(false, false), "{kind:?}");
            assert!(look(true, false) != look(true, true), "{kind:?}");
        }
        assert_eq!(Part::mech(MechKind::Trap, true, false), None);
    }
}
