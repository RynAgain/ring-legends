//! A yard with every bench, a furnished hall and the machines, drawn to
//! `$YARD_OUT` for looking at by hand.

use super::iso::dump::{Image, Unit, render};
use super::shapes::Thing;
use super::{Art, Baked, CitizenLook, Decor, MechLook, draw_chunk, lay_made, lay_mechs, lay_rooms};
use sim::{
    Furniture, ItemKind, LifeStage, Map, MaterialId, MechKind, Piece, Pos, Sex, Shape, Tile,
    WorkshopKind, material,
};
use std::path::PathBuf;
use std::time::Instant;

/// The yard's floor.
pub const Z: i32 = 5;
const CHUNKS: (i32, i32) = (3, 2);

pub struct Yard {
    pub map: Map,
    pub pieces: Vec<(Pos, Furniture)>,
    pub sites: Vec<(Pos, Piece)>,
    pub made: Vec<(Pos, MaterialId)>,
    mechs: Vec<(Pos, MechLook)>,
    items: Vec<(Pos, super::ItemLook)>,
}

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// Where the bench of each kind stands: four to a row.
pub fn bench_at(i: usize) -> Pos {
    let (x, y) = ((i % 4) as i32, (i / 4) as i32);
    at(3 + 5 * x, 3 + 5 * y)
}

pub const MACHINES: [Furniture; 28] = [
    Furniture::Axle,
    Furniture::Gear,
    Furniture::WaterWheel,
    Furniture::Windmill,
    Furniture::Treadmill,
    Furniture::Motor,
    Furniture::Pump,
    Furniture::ScrewPump,
    Furniture::Cistern,
    Furniture::Bellows,
    Furniture::Belt(0),
    Furniture::Belt(2),
    Furniture::Chute,
    Furniture::Lift,
    Furniture::Track,
    Furniture::MotorTrack,
    Furniture::TrackStop,
    Furniture::Catapult,
    Furniture::Depot,
    Furniture::CompostBin,
    Furniture::OfferingPlace,
    Furniture::ArcheryTarget,
    Furniture::Well,
    Furniture::ArmorStand,
    Furniture::Coffin,
    Furniture::Statue,
    Furniture::Chest,
    Furniture::Wardrobe,
];

/// What furnishes the hall.
pub const HALL: [Furniture; 5] = [
    Furniture::Bed,
    Furniture::Chair,
    Furniture::Table,
    Furniture::Bookcase,
    Furniture::WeaponRack,
];

impl Yard {
    fn put(&mut self, p: Pos, piece: Furniture, made: MaterialId) {
        for q in piece.footprint(p) {
            let here = if q == p { piece } else { Furniture::Annex };
            self.pieces.push((q, here));
            self.made.push((q, made));
        }
    }

    pub fn new() -> Yard {
        let mut map = Map::layered(CHUNKS.0, CHUNKS.1, 1, Z, &mut sim::Rng::new(3));
        let (sx, sy, sz) = map.size();
        for p in
            (0..sz).flat_map(|z| (0..sy).flat_map(move |y| (0..sx).map(move |x| Pos::new(x, y, z))))
        {
            let tile = if p.z == Z {
                Tile::new(material::BLOCK, Shape::Floor)
            } else {
                map.get(p).unwrap()
            };
            map.set(p, tile.with_revealed(true));
        }
        for (x, y) in (22..=33).flat_map(|x| (1..=12).map(move |y| (x, y))) {
            if x == 22 || x == 33 || y == 1 || y == 12 {
                map.set(
                    at(x, y),
                    Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
                );
            }
        }
        let mut yard = Yard {
            map,
            pieces: Vec::new(),
            sites: Vec::new(),
            made: Vec::new(),
            mechs: Vec::new(),
            items: Vec::new(),
        };
        for (i, kind) in WorkshopKind::ALL.into_iter().enumerate() {
            yard.put(bench_at(i), Furniture::Workshop(kind), material::WOOD);
        }
        // The hall.
        for (i, m) in [
            material::WOOD,
            material::OAK,
            material::BIRCH,
            material::BLOCK,
        ]
        .into_iter()
        .enumerate()
        {
            yard.put(at(23 + 2 * i as i32, 2), Furniture::Bed, m);
        }
        yard.put(at(32, 2), Furniture::WeaponRack, material::WOOD);
        yard.put(at(32, 3), Furniture::ArmorStand, material::WOOD);
        for y in 4..=6 {
            yard.put(at(23, y), Furniture::Bookcase, material::WOOD);
        }
        for (x, m) in [(26, material::PINE), (29, material::BLOCK)] {
            yard.put(at(x, 6), Furniture::Table, m);
            for (dx, dy) in [(0, -1), (0, 1), (1, 0), (-1, 0)] {
                yard.put(at(x + dx, 6 + dy), Furniture::Chair, m);
            }
        }
        yard.put(at(31, 10), Furniture::Well, material::BLOCK);
        for (x, kind) in [
            (23, ItemKind::Barrel),
            (24, ItemKind::Barrel),
            (25, ItemKind::Chair),
        ] {
            let look = super::ItemLook {
                kind,
                material: material::WOOD,
                quality: sim::Quality::Plain,
                below: [None, None],
                more: false,
                gem: None,
            };
            yard.items.push((at(x, 11), look));
        }
        for (p, kind, on) in [
            (at(28, 12), MechKind::Door, true),
            (at(33, 8), MechKind::Door, false),
            (at(25, 12), MechKind::Floodgate, true),
            (at(33, 5), MechKind::Grate, true),
            (at(25, 9), MechKind::Lever, false),
        ] {
            yard.map.set(
                p,
                Tile::new(material::BLOCK, Shape::Floor)
                    .with_revealed(true)
                    .with_blocked(on),
            );
            let look = MechLook {
                kind,
                on,
                facing: 0,
            };
            yard.mechs.push((p, look));
            yard.made.push((p, material::WOOD));
        }
        for (i, piece) in MACHINES.into_iter().enumerate() {
            let (x, y) = ((i % 8) as i32, (i / 8) as i32);
            yard.put(at(23 + 2 * x, 15 + 2 * y), piece, material::WOOD);
        }
        yard.put(at(25, 23), Furniture::Ballista, material::WOOD);
        for (p, f) in [
            (at(38, 3), Furniture::Workshop(WorkshopKind::Forge)),
            (at(43, 3), Furniture::Workshop(WorkshopKind::Loom)),
            (at(38, 7), Furniture::Workshop(WorkshopKind::Butcher)),
            (at(43, 7), Furniture::Workshop(WorkshopKind::Saw)),
            (at(38, 11), Furniture::Ballista),
            (at(43, 11), Furniture::Bed),
        ] {
            for q in f.footprint(p) {
                let here = if q == p { f } else { Furniture::Annex };
                yard.sites.push((q, Piece::Furniture(here)));
            }
        }
        yard
    }

    pub fn decor(&self, z: i32) -> Vec<Decor> {
        let (sx, sy, _) = self.map.size();
        let mut d = vec![Decor::default(); (sx * sy) as usize];
        lay_rooms(
            &self.map,
            &mut d,
            self.pieces.iter().copied(),
            self.sites.iter().copied(),
            std::iter::empty(),
            z,
        );
        lay_made(&self.map, &mut d, self.made.iter().copied(), z);
        lay_mechs(&self.map, &mut d, self.mechs.iter().copied(), z);
        for &(p, look) in self.items.iter().filter(|(p, _)| p.z == z) {
            d[(p.y * sx + p.x) as usize].item = Some(look);
        }
        d
    }

    fn people(&self, art: &Baked) -> Vec<Unit> {
        let look = CitizenLook::colony(LifeStage::Adult, Sex::Male, super::Outfit::Apron);
        let mut out = Vec::new();
        // One at work, one behind and one in front of a few benches.
        for i in [1, 3, 7] {
            for (dx, dy) in [(0, 0), (-1, -2), (1, 2)] {
                out.push(bench_at(i).offset(dx, dy, 0));
            }
        }
        out.extend([at(24, 3), at(27, 6), at(28, 11)]);
        out.into_iter()
            .map(|pos| Unit {
                pos,
                rgba: art.citizen(look),
                side: art.sprite_px(),
            })
            .collect()
    }
}

/// Where the picture of turn `rot` has the middle of a tile's floor.
fn middle(iso: &Image, rot: u8, tile: (i32, i32)) -> (i32, i32) {
    use super::iso::Frame;
    let (sx, sy) = (CHUNKS.0 * 16, CHUNKS.1 * 16);
    let (x, y) = Frame::new(rot, (sx, sy)).turn(tile);
    let (nx, ny) = if rot.is_multiple_of(2) {
        (sx, sy)
    } else {
        (sy, sx)
    };
    let foot = iso.h as i32 - 80;
    (
        iso.w as i32 / 2 + ((x - y) - (nx - ny) / 2) * 32,
        foot - (nx + ny - x - y - 1) * 16,
    )
}

fn flat(art: &Baked, yard: &Yard, decor: &[Decor]) -> Image {
    let (w, h) = ((CHUNKS.0 * 512) as usize, (CHUNKS.1 * 512) as usize);
    let mut out = Image::new(w, h);
    let mut chunk = vec![0u8; 512 * 512 * 4];
    for (cx, cy) in (0..CHUNKS.0).flat_map(|x| (0..CHUNKS.1).map(move |y| (x, y))) {
        draw_chunk(art, &yard.map, decor, Z, true, (cx, cy), &mut chunk);
        for y in 0..512 {
            let d = ((cy as usize * 512 + y) * w + cx as usize * 512) * 4;
            out.rgba[d..d + 2048].copy_from_slice(&chunk[y * 2048..(y + 1) * 2048]);
        }
    }
    out
}

pub fn out() -> PathBuf {
    let out = PathBuf::from(std::env::var("YARD_OUT").expect("set YARD_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    out
}

#[test]
#[ignore = "writes pictures to $YARD_OUT"]
fn dump_the_yard() {
    let (out, art, yard) = (out(), Baked::new(), Yard::new());
    let decor: Vec<Vec<Decor>> = (0..yard.map.size().2).map(|z| yard.decor(z)).collect();
    let top = flat(&art, &yard, &decor[Z as usize]);
    top.cut(0, 0, 672, 672)
        .zoomed(2)
        .save(&out.join("top-benches.png"));
    top.cut(672, 0, 864, 800)
        .zoomed(2)
        .save(&out.join("top-hall.png"));
    let people = yard.people(&art);
    for rot in 0..4 {
        let iso = render(&art, &yard.map, &decor, &people, (Z, 1), rot, &[]);
        let close = |of: &[(i32, i32)], row: usize, (w, h): (i32, i32)| {
            let high = of.len().div_ceil(row) * h as usize;
            let mut sheet = Image::new(row * w as usize, high);
            for (i, &(x, y)) in of.iter().enumerate() {
                let (x, y) = middle(&iso, rot, (x, y));
                let to = ((i % row) as i32 * w, (i / row) as i32 * h);
                sheet.paste(&iso, (x - w / 2, y - h * 3 / 5), (w, h), to);
            }
            sheet.zoomed(2)
        };
        let benches: Vec<_> = (0..16).map(|i| (bench_at(i).x, bench_at(i).y)).collect();
        let machines: Vec<_> = (0..24)
            .map(|i| (23 + 2 * (i % 8), 15 + 2 * (i / 8)))
            .collect();
        for (name, sheet) in [
            ("benches", close(&benches, 4, (224, 160))),
            ("machines", close(&machines, 8, (110, 90))),
            ("hall", close(&[(28, 6), (25, 23)], 1, (800, 440))),
        ] {
            sheet.save(&out.join(format!("iso-{name}-{rot}.png")));
        }
    }
}

/// What one chunk's level costs to bake, the first time and again.
#[test]
#[ignore = "timing"]
fn time_the_bake() {
    use super::iso::{Frame, Stamps, bake_layer};
    let yard = Yard::new();
    let (sx, sy, _) = yard.map.size();
    let decor = yard.decor(Z);
    for rot in 0..4 {
        let art = Baked::new();
        let stamps = Stamps::new(rot, art.px());
        let frame = Frame::new(rot, (sx, sy));
        let bake = || {
            let t = Instant::now();
            let mut bytes = 0;
            for (cx, cy) in (0..CHUNKS.0).flat_map(|x| (0..CHUNKS.1).map(move |y| (x, y))) {
                let chunk = (cx, cy);
                bytes += bake_layer(
                    &art,
                    &yard.map,
                    &decor,
                    &stamps,
                    frame,
                    chunk,
                    (Z, Z),
                    false,
                )
                .bytes();
            }
            (t.elapsed(), bytes)
        };
        let (first, bytes) = bake();
        let mut later: Vec<_> = (0..40).map(|_| bake().0).collect();
        later.sort();
        println!(
            "turn {rot}: first bake {first:?}, again (median of 40) {:?}, {} KB, for {} chunks",
            later[20],
            bytes / 1024,
            CHUNKS.0 * CHUNKS.1
        );
    }
}

fn empty_hall() -> Map {
    let air = Tile::new(material::AIR, Shape::Open).with_revealed(true);
    let mut map = Map::new(1, 1, 1, air);
    for (x, y) in (0..16).flat_map(|x| (0..16).map(move |y| (x, y))) {
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        map.set(at(x, y), floor);
    }
    map
}

const FORGE: Furniture = Furniture::Workshop(WorkshopKind::Forge);

/// `map` at level [`Z`] with a forge round (5, 5), built or only planned.
fn with_forge(map: &Map, built: bool) -> Vec<Decor> {
    let mut decor = vec![Decor::default(); 256];
    let tiles = FORGE.footprint(at(5, 5)).into_iter().map(|p| {
        let here = if p == at(5, 5) {
            FORGE
        } else {
            Furniture::Annex
        };
        (p, here)
    });
    let pieces = tiles.clone().filter(|_| built);
    let sites = tiles
        .filter(|_| !built)
        .map(|(p, f)| (p, Piece::Furniture(f)));
    lay_rooms(map, &mut decor, pieces, sites, std::iter::empty(), Z);
    decor
}

#[test]
fn a_tile_beside_a_workshop_holds_its_part_of_it() {
    let map = empty_hall();
    for built in [true, false] {
        let decor = with_forge(&map, built);
        for y in 0..16 {
            for x in 0..16 {
                let d = decor[(y * 16 + x) as usize];
                let (part, other) = if built {
                    (d.part, d.plan)
                } else {
                    (d.plan, d.part)
                };
                let stands = (4..=6).contains(&x) && (4..=6).contains(&y);
                let want = stands.then(|| (Thing::Piece(FORGE), x as u8 - 4, y as u8 - 4));
                assert_eq!(part.map(|p| (p.whole, p.x, p.y)), want, "({x}, {y})");
                assert_eq!(other, None);
            }
        }
    }
}

#[test]
fn a_planned_bench_is_a_broken_outline_on_the_floor() {
    use super::iso::{Frame, Kind, Stamps, bake_layer};
    let (map, art) = (empty_hall(), Baked::new());
    let (built, planned) = (with_forge(&map, true), with_forge(&map, false));
    for (x, y) in (4..7).flat_map(|x| (4..7).map(move |y| (x, y))) {
        let changed = |decor: &[Decor]| {
            let px = (art.px() * art.px()) as usize;
            let (mut bare, mut out) = (vec![[0; 3]; px], vec![[0; 3]; px]);
            art.paint(&map, Decor::default(), at(x, y), &mut bare);
            art.paint(&map, decor[(y * 16 + x) as usize], at(x, y), &mut out);
            bare.iter().zip(&out).filter(|(a, b)| a != b).count()
        };
        let (plan, whole) = (changed(&planned), changed(&built));
        assert!(plan > 10, "({x}, {y}) shows no plan");
        assert!(plan * 2 < whole, "({x}, {y}): {plan} of {whole}");
    }
    let shapes = |decor: &[Decor]| {
        let (stamps, frame) = (Stamps::new(0, art.px()), Frame::new(0, (16, 16)));
        let layer = bake_layer(&art, &map, decor, &stamps, frame, (0, 0), (Z, Z), false);
        let all = layer.pieces.iter();
        all.filter(|p| p.kind == Kind::Shape).count()
    };
    assert_eq!((shapes(&built), shapes(&planned)), (9, 0));
}

#[test]
fn benches_walls_and_people_hide_each_other_in_order() {
    use super::iso::{Frame, Kind, Stamps, bake_layer};
    let (mut map, art) = (empty_hall(), Baked::new());
    let wall = Tile::new(material::STONE, Shape::Wall).with_revealed(true);
    let ring = [at(3, 5), at(7, 5), at(5, 3), at(5, 7)];
    for p in ring {
        map.set(p, wall);
    }
    let mut decor = with_forge(&map, true);
    decor[5 * 16 + 5].item = Some(super::ItemLook {
        kind: sim::ItemKind::Barrel,
        material: material::WOOD,
        quality: sim::Quality::Plain,
        below: [None; 2],
        more: false,
        gem: None,
    });
    let levels = map.size().2;
    for rot in 0..4 {
        let frame = Frame::new(rot, (16, 16));
        let stamps = Stamps::new(rot, art.px());
        let layer = bake_layer(&art, &map, &decor, &stamps, frame, (0, 0), (Z, Z), false);
        let depth = |p: Pos, kind: Kind| {
            let piece = layer.pieces.iter().find(|q| q.at == p && q.kind == kind);
            layer.depth(frame, piece.expect("drawn"), levels)
        };
        let person = |p: Pos| frame.creature_depth((p.x as f32 + 0.5, p.y as f32 + 0.5), p.z);
        let near = |p: Pos| {
            let (x, y) = frame.turn((p.x, p.y));
            x + y
        };
        for p in FORGE.footprint(at(5, 5)) {
            let bench = depth(p, Kind::Shape);
            assert!(bench > depth(p, Kind::Block), "on its floor");
            assert!(bench < person(p), "behind who works there");
            for q in ring {
                assert_eq!(
                    bench < depth(q, Kind::Block),
                    near(p) < near(q),
                    "{p:?} {q:?}"
                );
                assert_eq!(bench < person(q), near(p) <= near(q), "{p:?} {q:?}");
            }
        }
        let item = depth(at(5, 5), Kind::Standing);
        assert!(depth(at(5, 5), Kind::Shape) < item && item < person(at(5, 5)));
    }
}
