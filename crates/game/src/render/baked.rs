//! The look as drawn: 32 pixels a tile, baked from the code art in
//! [`super::pixel`]. Ground is baked once into seamless sheets, and each
//! thing drawn over a tile into an overlay, so painting a tile copies and
//! blends pixels instead of working each one out.

use super::blood;
use super::body::citizen_sprite;
use super::flora::plant_pixel;
use super::pixel::{
    DIGIT_BACK, GLYPH, OPEN_DARK, PLAN, PX, SPRITE, STOCKPILE_HATCH, UNKNOWN, UNREACHABLE_BACK,
    animal_sprite, dig_color, digit_pixel, fleck, goods_color, goods_pixel, is_ramp_glyph,
    is_stair_glyph, item_pixel, material_color, mech_pixel, mix, monster_sprite, noise, plot_pixel,
    scale, standing_tree, tree_pixel, tree_shadow, zone_color,
};
use super::shapes::{Dot, Part, from_above};
use super::snow;
use super::turf;
use super::wood;
use super::{
    Around, Art, CitizenLook, Decor, Ghost, Goods, ItemLook, Mark, MechLook, MonsterLook,
    PlantLook, PlotLook, Pose, Rgb, TreeLook, citizen_frames, shore_banks,
};
use crate::land::{Corners, Land, Turf};
use crate::year::Year;
use sim::{Map, MaterialId, Piece, Pos, Shape, Species, Tile, ZoneKind, material};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

const GHOST_WALL: Rgb = [200, 205, 220];
const GHOST_FLOOR: Rgb = [210, 175, 120];
const GHOST_PLAN: Rgb = [255, 215, 110];
const GHOST_TREE: Rgb = [120, 200, 110];
const MARK_UP: Rgb = [255, 215, 110];
/// Beside what marks a tile, so it shows on sand and snow too.
const MARK_EDGE: Rgb = [38, 32, 30];
const MARK_DOWN: Rgb = [120, 200, 255];

/// Of 256, how much of ice and of the top of a wall deep snow hides, so
/// both still show what they are.
pub(crate) const ICE_HIDDEN: u32 = 214;
pub(crate) const TOP_HIDDEN: u32 = 226;

const AREA: usize = (PX * PX) as usize;
/// Ground sheets repeat every this many tiles.
pub(super) const SHEET_TILES: i32 = 16;
pub(super) const SHEET: i32 = SHEET_TILES * PX;

/// A seamless sheet of ground, `SHEET` pixels square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Ground {
    Floor(MaterialId),
    Rock(MaterialId),
    Water,
    Unknown,
}

/// One thing drawn over a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Layer {
    Shore(u8, Land),
    /// The wet bank alone, where foam is drawn apart.
    Bank(u8, Land),
    Stockpile,
    Burrow,
    Gather,
    Flood(u8),
    Lava(u8),
    Fire,
    /// What it is for, and whether on soil under the sky, which is
    /// of many colours.
    Zone(ZoneKind, bool),
    Plot(PlotLook),
    Plant(PlantLook),
    Tree(TreeLook),
    Part(Part, MaterialId),
    Plan(Part),
    Cart,
    Site(Piece),
    Goods(Goods),
    Item(ItemLook),
    Mech(MechLook, MaterialId),
    /// How it looks, and in which painting.
    Blood(sim::BloodLook, u8),
    Mark(Mark),
    Roof,
    Ghost(Ghost),
    Elsewhere {
        up: bool,
        down: bool,
    },
}

/// The pixels a layer changes: index, colour and how much of it to blend
/// in, where 255 replaces.
type Overlay = Vec<(u16, Rgb, u8)>;

/// Brightness per pixel, 256 leaves a pixel as it is.
type Shade = [u16; AREA];

/// Ground under the sky at one time of the year: three patches of each
/// land, kept apart as most tiles ask for one.
struct Turfs {
    tone: Year,
    even: bool,
    sheets: [OnceLock<turf::Sheet>; 24],
}

impl Turfs {
    fn new(tone: Year, even: bool) -> Arc<Turfs> {
        let sheets = [const { OnceLock::new() }; 24];
        Arc::new(Turfs { tone, even, sheets })
    }

    fn sheet(&self, turf: Turf) -> &turf::Sheet {
        let at = turf.land as usize * 3 + usize::from(turf.patch);
        self.sheets[at].get_or_init(|| turf::sheet(turf, self.even, self.tone))
    }

    fn empty(&self) -> bool {
        self.sheets.iter().all(|s| s.get().is_none())
    }

    /// The same ground at another time, made on a thread of its own, as it
    /// takes longer than a frame has.
    fn turned(&self, tone: Year) -> Arc<Turfs> {
        let new = Turfs::new(tone, self.even);
        let used = (0..24).filter(|&i| self.sheets[i].get().is_some());
        let used: Vec<usize> = used.collect();
        let made = new.clone();
        std::thread::spawn(move || {
            for i in used {
                made.sheet(Turf {
                    land: Land::ALL[i / 3],
                    patch: (i % 3) as u8,
                });
            }
        });
        new
    }
}

/// What the pictures are of now.
#[derive(Clone)]
struct Now {
    year: Year,
    turfs: Arc<Turfs>,
}

pub struct Baked {
    sheets: Mutex<HashMap<Ground, Arc<Vec<Rgb>>>>,
    now: RwLock<Now>,
    /// The ground being made for the next step of the year, which only the
    /// thread that makes it holds besides.
    next: Mutex<Option<Arc<Turfs>>>,
    layers: Mutex<HashMap<Layer, Arc<Overlay>>>,
    /// Floor shading by which sides border a wall, indexed by [`side_bits`].
    shadows: Vec<Shade>,
    /// Wall edge lighting by which sides border a wall.
    lips: Vec<Shade>,
    stair: Overlay,
    ramp: Overlay,
    /// See [`Baked::even`].
    even: bool,
}

impl Default for Baked {
    fn default() -> Baked {
        Baked::new()
    }
}

/// What a tile itself is drawn with.
#[derive(Clone, Copy)]
struct Under<'a> {
    /// Stands in for open water, when given.
    fill: Option<Rgb>,
    turf: Corners,
    now: &'a Now,
    /// How much snow lies there, if it is under the sky.
    cover: u8,
}

/// Where each row of pixels of the tile at `p` starts in a ground sheet. Each
/// level has its own place in the sheet so levels differ.
fn square(p: Pos) -> impl Iterator<Item = usize> {
    let sx = (p.x + 5 * p.z).rem_euclid(SHEET_TILES) * PX;
    let sy = (p.y + 11 * p.z).rem_euclid(SHEET_TILES) * PX;
    (0..PX).map(move |y| ((sy + y) * SHEET + sx) as usize)
}

fn copy_square(sheet: &[Rgb], p: Pos, out: &mut [Rgb]) {
    for (row, from) in out
        .as_chunks_mut::<{ PX as usize }>()
        .0
        .iter_mut()
        .zip(square(p))
    {
        row.copy_from_slice(&sheet[from..from + PX as usize]);
    }
}

const GLYPH_ON_SNOW: Rgb = [104, 116, 138];

/// Levels down that open air looks through before giving up.
const FAR_LEVELS: i32 = 12;

impl Baked {
    pub fn new() -> Baked {
        snow::prepare(false);
        let walls = |bits: usize| [0, 1, 2, 3].map(|i| bits >> i & 1 == 1);
        let glyph = |on: fn(i32, i32) -> bool| overlay(|dx, dy| on(dx, dy).then_some((GLYPH, 255)));
        Baked {
            sheets: Mutex::default(),
            now: RwLock::new(Now {
                year: Year::default(),
                turfs: Turfs::new(Year::default(), false),
            }),
            next: Mutex::default(),
            layers: Mutex::default(),
            shadows: (0..16).map(|b| shadow(walls(b))).collect(),
            lips: (0..16).map(|b| lip(walls(b))).collect(),
            stair: glyph(is_stair_glyph),
            ramp: glyph(is_ramp_glyph),
            even: false,
        }
    }

    /// Ground of one tone all over, for tiles of it that are laid side by
    /// side in any order.
    pub fn even() -> Baked {
        snow::prepare(true);
        let art = Baked {
            even: true,
            ..Baked::new()
        };
        art.now.write().expect("now").turfs = Turfs::new(Year::default(), true);
        art
    }

    fn sheet(&self, ground: Ground) -> Arc<Vec<Rgb>> {
        let mut sheets = self.sheets.lock().expect("sheet cache");
        sheets
            .entry(ground)
            .or_insert_with(|| Arc::new(bake_sheet(ground)))
            .clone()
    }

    fn layer(&self, layer: Layer) -> Arc<Overlay> {
        let mut layers = self.layers.lock().expect("layer cache");
        layers
            .entry(layer)
            .or_insert_with(|| Arc::new(bake_layer(layer, self.now().year)))
            .clone()
    }

    fn now(&self) -> Now {
        self.now.read().expect("now").clone()
    }

    /// Copies the tile at `p`'s square of a ground sheet into `out`.
    fn copy_ground(&self, ground: Ground, p: Pos, out: &mut [Rgb]) {
        copy_square(&self.sheet(ground), p, out);
    }

    /// Ground under the sky: where the corners of the tile differ, each has
    /// the part of it nearest to it, with a ragged edge between.
    fn turf(&self, under: Under, p: Pos, out: &mut [Rgb]) {
        let (first, others) = turf::others(under.turf);
        let turfs = &under.now.turfs;
        let sheet = turfs.sheet(first);
        copy_square(&sheet.pixels, p, out);
        for (kind, held) in others {
            let sheet = &turfs.sheet(kind).pixels;
            let edge = &turf::edges()[held];
            for (row, from) in out
                .as_chunks_mut::<{ PX as usize }>()
                .0
                .iter_mut()
                .zip(square(p))
            {
                let mut bits = edge[from / PX as usize];
                while bits != 0 {
                    let start = bits.trailing_zeros();
                    let end = start + (bits >> start).trailing_ones();
                    bits &= u32::MAX.checked_shl(end).unwrap_or(0);
                    let run = start as usize..end as usize;
                    row[run.clone()].copy_from_slice(&sheet[from..from + PX as usize][run]);
                }
            }
        }
        self.snow(under.cover, 256, |i| sheet.tall[i], p, out);
    }

    /// Lays snow on a tile, see [`snow::lay`].
    fn snow(&self, cover: u8, most: u32, tall: impl Fn(usize) -> bool, p: Pos, out: &mut [Rgb]) {
        snow::lay(out, square(p), cover, self.even, most, tall);
    }

    fn water(&self, map: &Map, p: Pos, under: Under, out: &mut [Rgb]) {
        let (banks, land) = (shore_banks(map, p), under.turf[0].land);
        if let Some(c) = under.fill {
            out.fill(c);
            if banks != 0 {
                apply(out, &self.layer(Layer::Bank(banks, land)));
            }
            return;
        }
        self.copy_ground(Ground::Water, p, out);
        if banks != 0 {
            apply(out, &self.layer(Layer::Shore(banks, land)));
        }
    }

    /// A floor, stair or ramp of `tile` seen directly.
    fn ground(&self, tile: Tile, p: Pos, around: Around, under: Under, out: &mut [Rgb]) {
        let m = tile.material();
        if m == material::SOIL && around.sky {
            self.turf(under, p, out);
        } else {
            self.copy_ground(Ground::Floor(m), p, out);
            if around.sky {
                let most = if m == material::ICE { ICE_HIDDEN } else { 256 };
                self.snow(under.cover, most, |_| false, p, out);
            }
        }
        if around.walls.contains(&true) {
            apply_shade(out, &self.shadows[side_bits(around)]);
        }
        // Pale marks are lost on snow.
        let marked = |out: &mut [Rgb], glyph: &Overlay| match around.sky && under.cover > 1 {
            true => glyph
                .iter()
                .for_each(|&(i, ..)| out[usize::from(i)] = GLYPH_ON_SNOW),
            false => apply(out, glyph),
        };
        match tile.shape() {
            Shape::Stair => marked(out, &self.stair),
            Shape::Ramp => {
                for c in out.iter_mut() {
                    *c = scale(*c, 1.08);
                }
                marked(out, &self.ramp);
            }
            _ => {}
        }
    }

    /// What shows through open air from the open level `below`: unknown
    /// rock dimly, a wall's colour, water or the floor, dimmed.
    fn seen_below(&self, map: &Map, below: Tile, p: Pos, under: Under, out: &mut [Rgb]) {
        if !below.revealed() {
            self.copy_ground(Ground::Unknown, p, out);
            blend_all(out, [0; 3], 102);
            return;
        }
        match below.shape() {
            Shape::Wall => {
                out.fill(material_color(below.material()));
                self.snow(under.cover, TOP_HIDDEN, |_| false, p, out);
                blend_all(out, [0; 3], 148);
            }
            Shape::Liquid => {
                self.water(map, p, under, out);
                blend_all(out, OPEN_DARK, 115);
            }
            Shape::Open => out.fill(OPEN_DARK),
            _ => {
                let around = Around {
                    sky: true,
                    walls: [false; 4],
                };
                self.ground(below, p, around, under, out);
                blend_all(out, OPEN_DARK, 115);
            }
        }
    }

    /// Open air over more open air: the first thing seen within
    /// [`FAR_LEVELS`] levels down, darker the further it is, so a cliff or
    /// valley floor is not a black void.
    fn far_floor(&self, map: &Map, p: Pos, under: Under, out: &mut [Rgb]) {
        let mut q = p.down();
        for depth in 2..=FAR_LEVELS {
            q = q.down();
            match map.get(q) {
                Some(t) if t.revealed() && t.shape() == Shape::Open => {}
                Some(t) => {
                    self.seen_below(map, t, q, under, out);
                    blend_all(out, OPEN_DARK, (25 * depth).min(200) as u8);
                    return;
                }
                None => break,
            }
        }
        out.fill(OPEN_DARK);
    }

    /// The tile itself, before anything over it.
    fn base(&self, map: &Map, tile: Tile, p: Pos, under: Under, out: &mut [Rgb]) {
        if !tile.revealed() {
            return self.copy_ground(Ground::Unknown, p, out);
        }
        match tile.shape() {
            Shape::Open => match map.get(p.down()) {
                Some(below) if below.revealed() && below.shape() == Shape::Open => {
                    self.far_floor(map, p, under, out)
                }
                Some(below) => self.seen_below(map, below, p.down(), under, out),
                None => out.fill(OPEN_DARK),
            },
            Shape::Wall => {
                let m = tile.material();
                let around = Around::of(map, p);
                self.copy_ground(Ground::Rock(m), p, out);
                if around.sky {
                    self.snow(under.cover, TOP_HIDDEN, |_| false, p, out);
                }
                apply_shade(out, &self.lips[side_bits(around)]);
            }
            Shape::Liquid => self.water(map, p, under, out),
            _ => self.ground(tile, p, Around::of(map, p), under, out),
        }
    }

    /// Paints the tile at `p`, over water all of the colour `fill` if given.
    fn paint_over(&self, map: &Map, decor: Decor, p: Pos, fill: Option<Rgb>, out: &mut [Rgb]) {
        let tile = map.get(p).expect("inside the map");
        let now = self.now();
        let cover = decor.snow.unwrap_or(now.year.cover);
        let open = tile.shape() == Shape::Open;
        let under = Under {
            fill,
            turf: decor.turf,
            now: &now,
            cover: if cover > 0 && open && !Around::of(map, p).sky {
                0
            } else {
                cover
            },
        };
        self.base(map, tile, p, under, out);
        if is_roof(map, tile, p) {
            apply(out, &self.layer(Layer::Roof));
        }
        let layers = [
            decor.ghost.map(Layer::Ghost),
            decor.stockpile.then_some(Layer::Stockpile),
            decor.burrow.then_some(Layer::Burrow),
            decor.gather.then_some(Layer::Gather),
            (decor.water > 0).then_some(Layer::Flood(decor.water)),
            (decor.magma > 0).then_some(Layer::Lava(decor.magma)),
            decor.fire.then_some(Layer::Fire),
            decor.zone.map(|kind| {
                let soil = tile.material() == material::SOIL;
                Layer::Zone(kind, soil && Around::of(map, p).sky)
            }),
            decor.plot.map(Layer::Plot),
            (decor.blood).map(|look| Layer::Blood(look, blood::variant(p))),
            decor.plant.map(Layer::Plant),
            decor.tree.map(Layer::Tree),
            decor.part.map(|part| Layer::Part(part, decor.made)),
            decor.cart.then_some(Layer::Cart),
            decor.plan.map(Layer::Plan).or(decor.site.map(Layer::Site)),
            decor.goods.map(Layer::Goods),
            decor.mech.map(|m| Layer::Mech(m, decor.made)),
            decor.item.map(Layer::Item),
            decor.mark.map(Layer::Mark),
            (decor.up || decor.down).then_some(Layer::Elsewhere {
                up: decor.up,
                down: decor.down,
            }),
        ];
        for layer in layers.into_iter().flatten() {
            match (layer, fill) {
                (Layer::Flood(depth), Some(fill)) => {
                    let (c, cover) = flood(depth);
                    let c = [0, 1, 2].map(|i| {
                        let (c, still) = (f32::from(c[i]), f32::from(STILL[i]));
                        let rest = (c - STILL_SHARE * still).max(0.0);
                        (rest + STILL_SHARE * f32::from(fill[i])).round() as u8
                    });
                    blend_all(out, c, cover);
                }
                _ => apply(out, &self.layer(layer)),
            }
        }
    }
}

impl Art for Baked {
    fn px(&self) -> i32 {
        PX
    }

    /// Unrevealed tiles are unknown rock and open tiles a dim view of what
    /// is below. Over the tile come, in order: stockpile hatching, zone
    /// tint, plot, blood, tree, furniture, site, goods, item and designation.
    fn paint(&self, map: &Map, decor: Decor, p: Pos, out: &mut [Rgb]) {
        self.paint_over(map, decor, p, None, out);
    }

    fn part_water(&self, map: &Map, decor: Decor, p: Pos, out: &mut [[u8; 4]]) -> bool {
        if decor.water == 0 && !shows_water(map, p) {
            return false;
        }
        let (mut dark, mut light) = (vec![[0; 3]; out.len()], vec![[0; 3]; out.len()]);
        self.paint_over(map, decor, p, Some([0; 3]), &mut dark);
        self.paint_over(map, decor, p, Some([255; 3]), &mut light);
        for ((o, d), l) in out.iter_mut().zip(dark).zip(light) {
            let share = u16::from(l[1].saturating_sub(d[1]));
            *o = [d[0], d[1], d[2], 255 - (share * 254 / 255) as u8];
        }
        true
    }

    fn year(&self, want: Year) -> Year {
        let now = self.now();
        if now.year == want {
            return want;
        }
        let mut next = self.next.lock().expect("next");
        let tone = want.tone();
        let turfs = if now.turfs.tone == tone {
            now.turfs
        } else if now.turfs.empty() {
            Turfs::new(tone, self.even)
        } else {
            let made = match next.take() {
                Some(made) if made.tone == tone => made,
                _ => now.turfs.turned(tone),
            };
            if Arc::strong_count(&made) > 1 {
                *next = Some(made);
                return now.year;
            }
            made
        };
        *self.now.write().expect("now") = Now { year: want, turfs };
        let mut layers = self.layers.lock().expect("layer cache");
        layers.retain(|layer, _| !matches!(layer, Layer::Plant(_) | Layer::Tree(_)));
        want
    }

    fn drawn(&self) -> Year {
        self.now.read().expect("now").year
    }

    fn sprite_px(&self) -> usize {
        SPRITE
    }

    fn citizen(&self, look: CitizenLook) -> Vec<u8> {
        citizen_sprite(look)
    }

    fn citizen_frames(&self, look: CitizenLook, pose: Pose) -> Vec<Vec<u8>> {
        citizen_frames(look, pose)
    }

    fn animal(&self, species: Species, tame: bool) -> Vec<u8> {
        animal_sprite(species, tame)
    }

    fn monster(&self, look: MonsterLook) -> Vec<u8> {
        monster_sprite(look)
    }
}

/// A built floor with a room under it, seen from above.
fn is_roof(map: &Map, tile: Tile, p: Pos) -> bool {
    tile.shape() == Shape::Floor
        && (matches!(tile.material(), material::BLOCK | material::WOOD)
            || material::wood_kind(tile.material()).is_some())
        && map.walkable(p.down())
}

fn side_bits(around: Around) -> usize {
    (0..4).fold(0, |b, i| b | usize::from(around.walls[i]) << i)
}

fn blend(c: Rgb, over: Rgb, alpha: u8) -> Rgb {
    if alpha == 255 {
        return over;
    }
    let (a, keep) = (u16::from(alpha), 255 - u16::from(alpha));
    [0, 1, 2].map(|i| ((u16::from(c[i]) * keep + u16::from(over[i]) * a + 127) / 255) as u8)
}

fn blend_all(out: &mut [Rgb], over: Rgb, alpha: u8) {
    for c in out.iter_mut() {
        *c = blend(*c, over, alpha);
    }
}

fn apply(out: &mut [Rgb], overlay: &Overlay) {
    for &(i, c, a) in overlay {
        out[usize::from(i)] = blend(out[usize::from(i)], c, a);
    }
}

fn apply_shade(out: &mut [Rgb], shade: &Shade) {
    for (c, &s) in out.iter_mut().zip(shade) {
        if s != 256 {
            *c = c.map(|v| (u32::from(v) * u32::from(s) / 256).min(255) as u8);
        }
    }
}

/// An overlay from what each pixel (`x`, `y`) of a tile shows.
fn overlay(at: impl Fn(i32, i32) -> Option<(Rgb, u8)>) -> Overlay {
    let mut out = Vec::new();
    for y in 0..PX {
        for x in 0..PX {
            if let Some((c, a)) = at(x, y) {
                out.push(((y * PX + x) as u16, c, a));
            }
        }
    }
    out
}

/// A broken line, dark between its dashes.
fn dash(on: bool, c: Rgb) -> (Rgb, u8) {
    if on { (c, 110) } else { (MARK_EDGE, 70) }
}

/// An overlay from what `part` shows from above.
fn shape(
    part: Part,
    made: MaterialId,
    look: impl Fn(i32, i32, Dot) -> Option<(Rgb, u8)>,
) -> Overlay {
    let dots = from_above(part, made).unwrap_or_default();
    overlay(|x, y| {
        let dot = *dots.get((y * PX + x) as usize)?;
        look(x, y, dot?)
    })
}

fn bake_layer(layer: Layer, year: Year) -> Overlay {
    match layer {
        Layer::Shore(banks, land) => shore(banks, land, true),
        Layer::Stockpile => overlay(|x, y| ((x + y) % 8 < 2).then_some((STOCKPILE_HATCH, 128))),
        Layer::Burrow => overlay(|x, y| ((x + 8 - y % 8) % 8 < 2).then_some(([90, 200, 120], 140))),
        Layer::Gather => overlay(|x, y| match (x % 4, y % 4) {
            (1, 1) => Some(([232, 112, 168], 200)),
            (2, 2) => Some((MARK_EDGE, 90)),
            _ => None,
        }),
        Layer::Cart => overlay(|x, y| {
            let body = (8..24).contains(&x) && (9..23).contains(&y);
            let inside = (10..22).contains(&x) && (11..21).contains(&y);
            body.then_some((if inside { [96, 70, 44] } else { [48, 48, 56] }, 255))
        }),
        Layer::Fire => overlay(|x, y| {
            let flame = (x * 3 + y * 5) % 7 < 3;
            Some((if flame { [255, 190, 40] } else { [220, 70, 20] }, 170))
        }),
        Layer::Bank(banks, land) => shore(banks, land, false),
        Layer::Flood(depth) => overlay(move |_, _| Some(flood(depth))),
        Layer::Lava(depth) => overlay(move |_, _| Some(([230, 90, 20], 100 + 20 * depth))),
        Layer::Zone(kind, soil) => overlay(|x, y| {
            let c = zone_color(kind);
            let dot = soil && x % 8 / 2 == 1 && y % 8 / 2 == 1;
            Some(if dot { (scale(c, 0.5), 150) } else { (c, 64) })
        }),
        Layer::Plot(look) => overlay(|dx, dy| plot_pixel(look, dx, dy).map(|c| (c, 255))),
        Layer::Plant(look) => overlay(|dx, dy| plant_pixel(look, year, dx, dy).map(|c| (c, 255))),
        Layer::Tree(look) => overlay(|dx, dy| {
            let shade = if look.sheds() { year.bare * 13 } else { 0 };
            standing_tree(look, year, dx, dy)
                .map(|c| (c, 255))
                .or((look.shades() && tree_shadow(look.form, dx, dy))
                    .then_some(([0; 3], 82 - shade)))
        }),
        Layer::Part(part, made) => shape(part, made, |_, _, dot| Some((dot.c, 255))),
        Layer::Plan(part) => shape(part, material::WOOD, |dx, dy, dot| {
            (dot.edge && (dx + dy) % 6 < 3).then_some((PLAN, 179))
        }),
        // Drawn as a plan, on every tile it takes.
        Layer::Site(Piece::Furniture(_)) => Overlay::default(),
        Layer::Site(Piece::Wall) => overlay(|dx, dy| {
            let inside = (2..PX - 2).contains(&dx) && (2..PX - 2).contains(&dy);
            let ring = dx <= 3 || dy <= 3 || dx >= PX - 4 || dy >= PX - 4;
            (inside && ring && (dx + dy) % 4 < 2).then_some((goods_color(material::BLOCK), 204))
        }),
        Layer::Site(Piece::Floor) => overlay(|dx, dy| {
            let frame = dx <= 1 || dy <= 1 || dx >= PX - 2 || dy >= PX - 2;
            (frame && (dx + dy) % 4 < 2).then_some((goods_color(material::WOOD), 204))
        }),
        Layer::Ghost(Ghost::Wall) => overlay(|dx, dy| {
            let ring = dx <= 2 || dy <= 2 || dx >= PX - 3 || dy >= PX - 3;
            ring.then_some(dash((dx + dy) % 4 < 2, GHOST_WALL))
        }),
        Layer::Ghost(Ghost::Floor) => overlay(|dx, dy| {
            let near = |v: i32| v <= 5 || v >= PX - 6;
            (near(dx) && near(dy) && (dx <= 1 || dy <= 1 || dx >= PX - 2 || dy >= PX - 2))
                .then_some((GHOST_FLOOR, 110))
        }),
        Layer::Ghost(Ghost::Tree(part, cave)) => overlay(|dx, dy| {
            let look = TreeLook {
                part,
                marked: false,
                cave,
                wood: material::WOOD,
                form: 0,
            };
            let solid = |x: i32, y: i32| tree_pixel(look, x, y).is_some();
            let rim = solid(dx, dy)
                && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|(ox, oy)| !solid(dx + ox, dy + oy));
            rim.then_some((GHOST_TREE, 130))
        }),
        Layer::Ghost(Ghost::Plan) => overlay(|dx, dy| {
            let ring = (3..PX - 3).contains(&dx) && (3..PX - 3).contains(&dy);
            let edge = dx <= 4 || dy <= 4 || dx >= PX - 5 || dy >= PX - 5;
            (ring && edge).then_some(dash((dx + dy) % 6 < 3, GHOST_PLAN))
        }),
        Layer::Elsewhere { up, down } => overlay(move |dx, dy| {
            let off = (dx - (PX - 6)).abs();
            if up && (3..8).contains(&dy) && off <= dy - 3 {
                Some((MARK_UP, 255))
            } else if down && (PX - 8..PX - 3).contains(&dy) && off <= PX - 4 - dy {
                Some((MARK_DOWN, 255))
            } else if (up && (1..9).contains(&dy) && off < dy)
                || (down && (PX - 9..PX - 1).contains(&dy) && off <= PX - 2 - dy)
            {
                Some((MARK_EDGE, 120))
            } else {
                None
            }
        }),
        Layer::Roof => overlay(|_, dy| (dy % 4 == 0).then_some(([40, 28, 20], 90))),
        Layer::Site(Piece::Stair | Piece::Ramp) => overlay(|dx, dy| {
            let inside = (2..PX - 2).contains(&dx) && (2..PX - 2).contains(&dy);
            (inside && dy % 4 < 2).then_some((goods_color(material::WOOD), 204))
        }),
        Layer::Site(Piece::Mechanism(_)) => overlay(|dx, dy| {
            let ring = dx <= 3 || dy <= 3 || dx >= PX - 4 || dy >= PX - 4;
            (ring && (dx + dy) % 4 < 2).then_some((goods_color(material::STONE), 204))
        }),
        Layer::Mech(look, made) => overlay(move |dx, dy| {
            mech_pixel(look, dx, dy).map(|c| (wood::furnish(c, made, dx, dy), 255))
        }),
        Layer::Blood(look, variant) => blood::over(look, variant),
        Layer::Goods(goods) => overlay(|dx, dy| goods_pixel(goods, dx, dy).map(|c| (c, 255))),
        Layer::Item(item) => overlay(|dx, dy| item_pixel(item, dx, dy).map(|c| (c, 255))),
        Layer::Mark(mark) => {
            let back = if mark.unreachable {
                UNREACHABLE_BACK
            } else {
                DIGIT_BACK
            };
            let color = dig_color(mark.kind);
            overlay(move |dx, dy| {
                let edge = dx <= 1 || dy <= 1 || dx >= PX - 2 || dy >= PX - 2;
                if let Some(d) = digit_pixel(mark.priority.level(), dx, dy, color, back) {
                    Some((d, 255))
                } else if edge && (dx + dy) % 8 < 4 {
                    Some((color, 255))
                } else {
                    (!mark.blueprint).then_some((color, 77))
                }
            })
        }
    }
}

/// A narrow wet bank, broken foam and a band of shallow water. The
/// repeating pattern wraps across tile edges. Diagonal banks soften the
/// inside corners where two tiles of open water meet a bend in the shore.
fn shore(banks: u8, land: Land, foam: bool) -> Overlay {
    let [wet, dry] = turf::bank(land);
    overlay(|x, y| {
        let sides = [y, PX - 1 - x, PX - 1 - y, x];
        let along = [x, y, x, y];
        let mut distance = PX * 2;
        for i in 0..4 {
            if banks & (1 << i) != 0 {
                let ripple = [0, 0, 0, 1, 1, 1, 0, 0][(along[i] % 8) as usize];
                distance = distance.min((sides[i] - ripple).max(0));
            }
            let next = (i + 1) % 4;
            let corner = 1 << (i + 4);
            if banks & corner != 0 && banks & ((1 << i) | (1 << next)) == 0 {
                distance = distance.min(2 * (sides[i] + sides[next]) + 3);
            }
        }
        let grain = noise(x, y, 41) % 8;
        match distance {
            0 => Some((wet, 228)),
            1..=2 => Some((dry, 193)),
            _ if !foam => None,
            3..=4 if grain < 5 => Some(([184, 220, 200], 158)),
            3..=10 => Some(([56, 145, 151], (11 - distance) as u8 * 20)),
            _ => None,
        }
    })
}

/// The colour and cover of water 1 to 7 deep. The colour falls faster than
/// the cover rises, so each depth is darker than the last over any floor,
/// light or dark.
fn flood(depth: u8) -> (Rgb, u8) {
    (
        [60 - 7 * depth, 140 - 16 * depth, 235 - 25 * depth],
        150 + 15 * depth,
    )
}

/// How much of a flood's colour is moving water, and that water's colour
/// when it stands still, as `water.wesl` has it.
const STILL_SHARE: f32 = 0.12;
const STILL: Rgb = [60, 110, 170];

/// Whether open water shows at `p`: there, or down through open air.
fn shows_water(map: &Map, p: Pos) -> bool {
    (0..=FAR_LEVELS)
        .map_while(|d| map.get(p.offset(0, 0, -d)).filter(|t| t.revealed()))
        .find(|t| t.shape() != Shape::Open)
        .is_some_and(|t| t.shape() == Shape::Liquid)
}

fn to_shade(f: f32) -> u16 {
    (f * 256.0).round() as u16
}

/// Walls cast a short shadow over the floor beside them.
fn shadow(walls: [bool; 4]) -> Shade {
    let mut out = [256; AREA];
    for (i, s) in out.iter_mut().enumerate() {
        let (x, y) = (i as i32 % PX, i as i32 / PX);
        let to = [y, PX - 1 - x, PX - 1 - y, x];
        if let Some(d) = (0..4).filter(|&i| walls[i]).map(|i| to[i]).min()
            && d < 7
        {
            *s = to_shade(0.62 + 0.054 * d as f32);
        }
    }
    out
}

/// Walls are lit from the north: a bright lip where a wall meets open
/// floor above it, a dark one below, dimmer ones at the sides.
fn lip([north, east, south, west]: [bool; 4]) -> Shade {
    let mut out = [256; AREA];
    for (i, s) in out.iter_mut().enumerate() {
        let (x, y) = (i as i32 % PX, i as i32 / PX);
        if !north && y < 3 {
            *s = to_shade(1.28);
        } else if !south && y >= PX - 5 {
            *s = to_shade(0.55);
        } else if (!west && x < 2) || (!east && x >= PX - 2) {
            *s = to_shade(0.8);
        }
    }
    out
}

/// Noise that varies smoothly over `cell` pixels, in 0..1, wrapping at the
/// sheet's edges so the sheet tiles without a seam. `cell` divides `SHEET`.
pub(super) fn patches(wx: i32, wy: i32, seed: i32, cell: i32) -> f32 {
    debug_assert_eq!(SHEET % cell, 0);
    let n = SHEET / cell;
    let (gx, gy) = (wx.div_euclid(cell), wy.div_euclid(cell));
    let (fx, fy) = (
        wx.rem_euclid(cell) as f32 / cell as f32,
        wy.rem_euclid(cell) as f32 / cell as f32,
    );
    let corner = |x: i32, y: i32| {
        (noise(x.rem_euclid(n), y.rem_euclid(n), seed ^ 0x5bd1) % 1024) as f32 / 1023.0
    };
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (smooth(fx), smooth(fy));
    let top = corner(gx, gy) * (1.0 - sx) + corner(gx + 1, gy) * sx;
    let bottom = corner(gx, gy + 1) * (1.0 - sx) + corner(gx + 1, gy + 1) * sx;
    top * (1.0 - sy) + bottom * sy
}

/// Natural rock seen from above: mottled, with darker cracks that break
/// off rather than closing into loops.
fn water_pixel(wx: i32, wy: i32) -> Rgb {
    let t = patches(wx, wy, 13, 32) * 0.6 + patches(wx, wy, 19, 8) * 0.4;
    let ripple = (patches(wx, wy, 23, 16) - 0.5).abs() < 0.03;
    let c = scale(material_color(material::WATER), 0.8 + t * 0.4);
    if ripple {
        mix(c, [190, 220, 240], 0.35)
    } else {
        c
    }
}

fn rock_pixel(base: Rgb, wx: i32, wy: i32) -> Rgb {
    let t = patches(wx, wy, 1, 16) * 0.6 + patches(wx, wy, 3, 8) * 0.4;
    let crack = (patches(wx, wy, 11, 32) - 0.5).abs() < 0.018 && patches(wx, wy, 17, 16) > 0.5;
    let n = noise(wx, wy, 1);
    let c = scale(base, 0.78 + t * 0.34 + (n % 7) as f32 / 100.0);
    if crack { scale(c, 0.7) } else { c }
}

/// Dug floor: packed earth for soil, worn rock otherwise.
fn floor_pixel(base: Rgb, m: MaterialId, wx: i32, wy: i32) -> Rgb {
    if m == material::ICE {
        let n = noise(wx, wy, 7);
        return scale(base, 0.92 + (n % 9) as f32 / 60.0);
    }
    if material::wood_kind(m).is_some() {
        // Boards with a seam between.
        let seam = if wy % 8 == 0 { 0.7 } else { 1.0 };
        return scale(base, seam * wood::grain(m, wx, wy));
    }
    let n = noise(wx, wy, 2);
    let grain = 0.93 + (n % 13) as f32 / 100.0;
    let (cell, depth) =
        if m == material::SOIL || m == material::MUD || material::cavern_layer(m).is_some() {
            (16, 0.16)
        } else {
            (32, 0.14)
        };
    scale(base, (0.5 + patches(wx, wy, 2, cell) * depth) * grain)
}

/// Cut blocks in courses of four a tile, every other course offset.
fn block_pixel(base: Rgb, wx: i32, wy: i32) -> Rgb {
    let (x, y) = (wx % PX, wy % PX);
    let offset = if (y / 8) % 2 == 0 { 0 } else { 8 };
    let mortar = y % 8 == 0 || (x + offset) % 16 == 0;
    let n = noise(wx, wy, 4);
    scale(
        base,
        if mortar {
            0.72
        } else {
            0.92 + (n % 17) as f32 / 100.0
        },
    )
}

fn bake_sheet(ground: Ground) -> Vec<Rgb> {
    let at = |wx: i32, wy: i32| match ground {
        Ground::Floor(m) => floor_pixel(material_color(m), m, wx, wy),
        Ground::Rock(material::BLOCK) => block_pixel(material_color(material::BLOCK), wx, wy),
        // A wall of boards standing upright.
        Ground::Rock(m) if material::wood_kind(m).is_some() => {
            let seam = if wx % 8 == 0 { 0.68 } else { 1.0 };
            scale(material_color(m), seam * wood::grain(m, wy, wx))
        }
        Ground::Rock(m) => match fleck(m) {
            Some((c, rate)) if noise(wx, wy, 5) % 37 < rate => c,
            _ => rock_pixel(material_color(m), wx, wy),
        },
        Ground::Water => water_pixel(wx, wy),
        Ground::Unknown => scale(UNKNOWN, 0.9 + (noise(wx, wy, 6) % 9) as f32 / 50.0),
    };
    (0..SHEET)
        .flat_map(|wy| (0..SHEET).map(move |wx| (wx, wy)))
        .map(|(wx, wy)| at(wx, wy))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_natural_material_has_a_name_a_colour_and_veins_have_flecks() {
        let natural = (0..=material::DIAMOND).filter(|&m| {
            !matches!(
                material::kind(m),
                material::Kind::Goods | material::Kind::Air
            )
        });
        for m in natural {
            assert_ne!(super::super::material_name(m), "unknown", "{m}");
            assert_ne!(material_color(m), [200, 0, 200], "{m}");
            let sheet = bake_sheet(Ground::Rock(m));
            match fleck(m) {
                Some((c, _)) => assert!(sheet.contains(&c), "{m} shows no flecks"),
                None => assert!(!material::is_vein(m), "{m}"),
            }
        }
        assert_eq!(
            super::super::material_name(material::SYLUVEL),
            "syluvel thread"
        );
    }

    #[test]
    fn water_is_drawn_blue() {
        let water = Tile::new(material::WATER, Shape::Liquid).with_revealed(true);
        let map = Map::new(1, 1, 1, water);
        let (art, p) = (Baked::new(), Pos::new(3, 3, 3));
        let mut out = vec![[0; 3]; AREA];
        art.base(&map, water, p, bare(&art.now()), &mut out);
        let mut sheet = vec![[0; 3]; AREA];
        art.copy_ground(Ground::Water, p, &mut sheet);
        assert_eq!(out, sheet);
        assert!(out.iter().all(|&[r, g, b]| b > r + 40 && b > g + 20));
        assert!(out.windows(2).any(|w| w[0] != w[1]));
    }

    #[test]
    fn shore_shades_the_water_near_land_and_preserves_the_deep_center() {
        let open = Tile::new(material::AIR, Shape::Open).with_revealed(true);
        let water = Tile::new(material::WATER, Shape::Liquid).with_revealed(true);
        let bank = Tile::new(material::SOIL, Shape::Floor).with_revealed(true);
        let (art, p) = (Baked::new(), Pos::new(3, 3, 3));
        let mut map = Map::new(1, 1, 1, open);
        map.set(p, water);
        let paint = |map: &Map, tile, at| {
            let mut out = vec![[0; 3]; AREA];
            art.base(map, tile, at, bare(&art.now()), &mut out);
            out
        };
        let deep = paint(&map, water, p);
        let deep_below = paint(&map, open, p.up());
        let north = p.offset(0, -1, 0);
        map.set(north.down(), water);
        assert_eq!(paint(&map, water, p), deep, "the river continues downhill");
        map.set(north.down(), bank);
        let shore = paint(&map, water, p);
        let strip = PX as usize;
        assert_ne!(&shore[..strip], &deep[..strip]);
        assert_ne!(&shore[5 * strip..6 * strip], &deep[5 * strip..6 * strip]);
        assert_eq!(&shore[12 * strip..], &deep[12 * strip..]);
        assert_ne!(paint(&map, open, p.up()), deep_below);

        map.set(north.down(), open);
        map.set(p.offset(1, -1, 0), bank);
        let corner = paint(&map, water, p);
        assert_ne!(corner[strip - 1], deep[strip - 1]);
        assert_eq!(corner[0], deep[0]);
    }

    #[test]
    fn ground_noise_wraps_at_the_sheet_edge() {
        for cell in [8, 16, 32, 64] {
            for (x, y) in [(0, 0), (5, 300), (SHEET - 1, 17)] {
                assert_eq!(
                    patches(x, y, 3, cell),
                    patches(x + SHEET, y - SHEET, 3, cell)
                );
            }
        }
    }

    #[test]
    fn ghosts_and_markers_change_the_pixels_and_each_kind_looks_different() {
        let art = Baked::new();
        let map = Map::layered(1, 1, 1, 8, &mut sim::Rng::new(1));
        let p = Pos::new(3, 3, 8);
        let paint = |decor: Decor| {
            let mut out = vec![[0; 3]; (PX * PX) as usize];
            art.paint(&map, decor, p, &mut out);
            out
        };
        let plain = paint(Decor::default());
        let looks = [
            Decor {
                ghost: Some(Ghost::Wall),
                ..Decor::default()
            },
            Decor {
                ghost: Some(Ghost::Floor),
                ..Decor::default()
            },
            Decor {
                ghost: Some(Ghost::Plan),
                ..Decor::default()
            },
            Decor {
                ghost: Some(Ghost::Tree(sim::TreePart::Crown, false)),
                ..Decor::default()
            },
            Decor {
                ghost: Some(Ghost::Tree(sim::TreePart::Trunk, false)),
                ..Decor::default()
            },
            Decor {
                up: true,
                ..Decor::default()
            },
            Decor {
                down: true,
                ..Decor::default()
            },
        ]
        .map(paint);
        for (i, look) in looks.iter().enumerate() {
            assert_ne!(*look, plain, "look {i} draws nothing");
            for other in &looks[i + 1..] {
                assert_ne!(look, other);
            }
        }
        let faint = looks[0].iter().zip(&plain).filter(|(a, b)| a != b).count();
        assert!(faint < (PX * PX) as usize / 2, "a ghost is an outline");
        let up = Decor {
            up: true,
            ..Decor::default()
        };
        let both = paint(Decor { down: true, ..up });
        assert!(both != looks[5] && both != looks[6]);
    }

    #[test]
    fn layers_are_baked_once_and_blend_by_their_alpha() {
        let art = Baked::new();
        let a = art.layer(Layer::Stockpile);
        assert!(Arc::ptr_eq(&a, &art.layer(Layer::Stockpile)));
        assert!(!a.is_empty() && a.len() < AREA);
        assert_eq!(blend([10, 20, 30], [200; 3], 255), [200; 3]);
        assert_eq!(blend([10, 20, 30], [200; 3], 0), [10, 20, 30]);
        assert_eq!(blend([0; 3], [200; 3], 128), [100; 3]);
        assert_eq!(blend([0; 3], [1; 3], 128), [1; 3], "rounds to nearest");
    }

    fn bare(now: &Now) -> Under<'_> {
        Under {
            fill: None,
            turf: Corners::default(),
            now,
            cover: 0,
        }
    }

    fn brightness(out: &[Rgb]) -> u32 {
        out.iter()
            .map(|c| c.iter().map(|&v| u32::from(v)).sum::<u32>())
            .sum()
    }

    #[test]
    fn each_water_depth_is_darker_than_the_one_before() {
        let art = Baked::new();
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        let map = Map::new(1, 1, 1, floor);
        let p = Pos::new(3, 3, 3);
        let mut base = vec![[0; 3]; AREA];
        art.base(&map, floor, p, bare(&art.now()), &mut base);
        let shades: Vec<u32> = (1..=7)
            .map(|depth| {
                let mut out = base.clone();
                apply(&mut out, &art.layer(Layer::Flood(depth)));
                brightness(&out)
            })
            .collect();
        assert!(shades.windows(2).all(|w| w[1] < w[0]), "{shades:?}");
    }

    #[test]
    fn open_air_shows_the_ground_far_below_dimmer_the_further_it_is() {
        let open = Tile::new(material::AIR, Shape::Open).with_revealed(true);
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        let art = Baked::new();
        let top = Pos::new(3, 3, 14);
        let paint = |levels: i32| {
            let mut map = Map::new(1, 1, 1, open);
            map.set(top.offset(0, 0, -levels), floor);
            let mut out = vec![[0; 3]; AREA];
            art.base(&map, open, top, bare(&art.now()), &mut out);
            out
        };
        let void = vec![OPEN_DARK; AREA];
        let (near, far) = (paint(3), paint(8));
        assert_ne!(near, void, "a valley floor 3 levels down is a black void");
        assert_ne!(far, void, "a valley floor 8 levels down is a black void");
        assert!(brightness(&far) < brightness(&near));
        assert_eq!(
            paint(FAR_LEVELS + 1),
            void,
            "it looks no further than FAR_LEVELS"
        );
    }

    #[test]
    fn levels_take_different_squares_of_the_sheet() {
        let art = Baked::new();
        let mut tiles = [vec![[0; 3]; AREA], vec![[0; 3]; AREA]];
        for (z, out) in tiles.iter_mut().enumerate() {
            art.copy_ground(Ground::Unknown, Pos::new(3, 3, z as i32), out);
        }
        assert_ne!(tiles[0], tiles[1]);
    }
}
