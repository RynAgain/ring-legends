//! Pictures of mourners at coffins and a plain grave in the three views,
//! for looking at by hand: `cargo test -p game --bin ring-legends --
//! --ignored fps::mourning_shots`. Pictures go to `$MOURNING_OUT`. Below
//! them, what the visits cost.

use super::tomb_shots::shoot_all;
use crate::hud::{self, SitePage};
use crate::view::View;
use crate::{FLAT_DEPTH, SURFACE, Sim};
use sim::{
    Area, CitizenId, Command, Folk, Home, PersonId, Pos, Shape, Tile, World, ZoneKind, material,
};

const Z: i32 = SURFACE - 3;
const FAMILY: Pos = Pos::new(34, 13, Z);
const ALONE: Pos = Pos::new(40, 13, Z);
const PLAIN: Pos = Pos::new(37, 19, Z);
/// A coffin in a tomb and one outside of it, both empty.
const EMPTY: [Pos; 2] = [Pos::new(43, 13, Z), Pos::new(45, 13, Z)];

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// Grown people of one town with at least `n` close kin there, each with
/// those kin, and no one twice.
fn families(world: &World, n: usize) -> Vec<(PersonId, Vec<PersonId>)> {
    let people = world.people();
    let mut used = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    let in_town = |p: &PersonId| {
        let who = people.get(*p);
        let walks = who.age(people.year) >= 3;
        who.alive() && walks && matches!(who.home, Home::Town(_))
    };
    for dead in (0..people.len() as PersonId).filter(in_town) {
        let who = people.get(dead);
        if used.contains(&dead) || who.age(people.year) < who.folk.adult_age() {
            continue;
        }
        let near = (0..people.len() as PersonId).filter(in_town);
        let kin: Vec<PersonId> = near
            .filter(|&p| p != dead && !used.contains(&p) && people.direct_kin(dead, p))
            .collect();
        if kin.len() >= n {
            used.insert(dead);
            used.extend(kin.iter().copied());
            out.push((dead, kin));
        }
    }
    out
}

fn bury(world: &mut World, dead: PersonId, kin: &[PersonId], grave: Pos) -> Vec<CitizenId> {
    let who = world.settle_for_tests(dead, grave);
    let kin = kin
        .iter()
        .enumerate()
        .map(|(i, &p)| world.settle_for_tests(p, Pos::new(33 + i as i32, 22, grave.z)))
        .collect();
    world.die_for_tests(who, grave);
    kin
}

/// A hall under the ground with a family's coffin, one that one person
/// comes to, a plain grave and two empty coffins, and everybody who mourns
/// at their place.
pub(crate) fn hall() -> Sim {
    let mut map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    for p in Area::new(at(29, 9), at(47, 25)).positions() {
        for p in [p, p.up()] {
            let tile = map.get(p).expect("inside");
            map.set(p, tile.with_revealed(true));
        }
    }
    for p in Area::new(at(30, 10), at(46, 24)).positions() {
        let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
        map.set(p, floor);
    }
    let mut world = World::new(map);
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    for p in [FAMILY, ALONE, PLAIN, EMPTY[0]] {
        world.submit(Command::SetZone {
            area: Area::single(p),
            zone: Some(ZoneKind::Tomb),
        });
    }
    world.submit(Command::SpawnCitizen { at: at(44, 23) });
    world.apply_pending();
    for (p, made) in [
        (FAMILY, material::OAK),
        (ALONE, material::MARBLE),
        (EMPTY[0], material::PINE),
        (EMPTY[1], material::PINE),
    ] {
        world.put_coffin_for_tests(p, made);
    }
    let of = families(&world, 4);
    let folk = |p: PersonId| world.people().get(p).folk;
    let men = of
        .iter()
        .find(|f| folk(f.0) == Folk::Men)
        .expect("men")
        .clone();
    let mut rest = of.iter().filter(|f| f.0 != men.0);
    let (one, two) = (rest.next().expect("more"), rest.next().expect("more"));
    let mut mourn: Vec<CitizenId> = Vec::new();
    mourn.extend(bury(
        &mut world,
        men.0,
        &men.1[..men.1.len().min(5)],
        FAMILY,
    ));
    mourn.extend(bury(&mut world, one.0, &one.1[..1], ALONE));
    mourn.extend(bury(&mut world, two.0, &two.1[..2], PLAIN));
    all_come(world, &mourn)
}

/// Runs until all of `mourn` stand at their graves.
fn all_come(mut world: World, mourn: &[CitizenId]) -> Sim {
    for id in world
        .citizens()
        .iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>()
    {
        world.submit(Command::SetLabors {
            citizen: id,
            labors: sim::Labors::NONE,
        });
    }
    let mut came = std::collections::BTreeSet::new();
    for _ in 0..600 {
        came.extend(
            mourn
                .iter()
                .filter(|&&c| world.mourning_at(c).is_some())
                .copied(),
        );
        if mourn.iter().all(|&c| world.mourning_at(c).is_some()) {
            return Sim::running(world);
        }
        world.step();
    }
    let all: Vec<_> = mourn
        .iter()
        .filter(|c| !came.contains(c))
        .map(|&c| {
            let who = world.citizens().get(c).expect("lives");
            let of: Vec<_> = (world.graves().values())
                .filter(|&&d| world.mourners_of(d).any(|m| m.0 == c))
                .collect();
            (of, hud::doing(&world, c, who), who.pos, who.needs)
        })
        .collect();
    panic!("not all of them came together: {all:?}");
}

/// A family at a coffin and one person at a plain grave, in deep snow under
/// the open sky.
fn snowed() -> (Sim, [Pos; 2]) {
    let map = sim::Map::layered(4, 4, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(3));
    let (_, _, sz) = map.size();
    let z = (0..sz)
        .rev()
        .find(|&z| map.walkable(Pos::new(34, 13, z)))
        .expect("ground");
    let graves = [Pos::new(34, 13, z), Pos::new(38, 14, z)];
    let mut world = World::new(map);
    world.set_people(sim::Register::every_folk_for_tests(7));
    world.set_migration(false);
    let mut lands = world.world_map().clone();
    lands.climate = Some(sim::Climate {
        temperature: -8,
        rain: 100,
    });
    world.set_world_map(lands);
    for p in graves {
        world.submit(Command::SetZone {
            area: Area::single(p),
            zone: Some(ZoneKind::Tomb),
        });
    }
    while world.snow_depth() < 500 {
        world.step();
    }
    world.submit(Command::SpawnCitizen {
        at: Pos::new(44, 23, z),
    });
    world.apply_pending();
    world.put_coffin_for_tests(graves[0], material::OAK);
    let of = families(&world, 3);
    let mut mourn = bury(&mut world, of[0].0, &of[0].1[..3], graves[0]);
    mourn.extend(bury(&mut world, of[1].0, &of[1].1[..1], graves[1]));
    (all_come(world, &mourn), graves)
}

#[test]
#[ignore = "draws with the GPU to $MOURNING_OUT"]
fn pictures_of_mourners_in_snow() {
    let dir = std::env::var("MOURNING_OUT").expect("MOURNING_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    let (sim, [coffin, _]) = snowed();
    let z = coffin.z;
    shoot_all(
        sim,
        &dir,
        &[
            ("snow-flat", false, 0, coffin.offset(2, 1, 0), 0.25),
            ("snow-iso", true, 0, coffin.offset(2, 1, 0), 0.35),
        ],
        &[
            ("snow-fp-coffin", Pos::new(36, 17, z), (34.5, 13.5), -0.2),
            ("snow-fp-grave", Pos::new(40, 17, z), (38.5, 14.5), -0.25),
        ],
    );
}

#[test]
#[ignore = "draws with the GPU to $MOURNING_OUT"]
fn pictures_of_mourners() {
    let dir = std::env::var("MOURNING_OUT").expect("MOURNING_OUT is a folder");
    std::fs::create_dir_all(&dir).expect("a folder");
    shoot_all(
        hall(),
        &dir,
        &[
            ("flat-family", false, 0, FAMILY, 0.2),
            ("flat-alone", false, 0, ALONE, 0.2),
            ("flat-plain", false, 0, PLAIN, 0.2),
            ("flat-all", false, 0, at(38, 16), 0.5),
            ("iso-family", true, 0, FAMILY, 0.3),
            ("iso-alone", true, 0, ALONE, 0.3),
            ("iso-plain", true, 0, PLAIN, 0.3),
            ("iso-turned", true, 2, FAMILY, 0.3),
            ("iso-all", true, 0, at(38, 16), 0.6),
        ],
        &[
            ("fp-family", at(35, 17), (34.5, 13.5), -0.2),
            ("fp-alone", at(42, 15), (40.5, 13.5), -0.25),
            ("fp-plain", at(38, 22), (37.5, 19.5), -0.25),
            ("fp-plate", at(39, 14), (40.4, 13.9), -0.45),
            ("fp-plate-far", at(38, 15), (40.5, 13.9), -0.35),
            ("fp-empty", at(44, 15), (44.5, 13.5), -0.5),
        ],
    );
}

fn view_on(world: &World, p: Pos) -> View {
    let mut view = crate::tests::test_view();
    (view.z, view.hover) = (p.z, Some(p));
    view.pick_citizen_or_site(world, None);
    view
}

#[test]
fn a_click_on_a_coffin_or_a_grave_says_whose_last_resting_place_it_is() {
    let sim = hall();
    let world = &sim.world;
    for (grave, many) in [(FAMILY, 4..=5), (ALONE, 1..=1), (PLAIN, 2..=2)] {
        let view = view_on(world, grave);
        assert_eq!(view.site_page, Some(SitePage::Grave(grave)));
        let rows = crate::pages::site_page_rows(world, &view, SitePage::Grave(grave));
        let lines: Vec<_> = rows.into_iter().flatten().collect();
        let dead = world.people().get(world.buried_at(grave).expect("taken"));
        let title = format!("Final resting place of {}", dead.name());
        assert_eq!(lines[0].1, title);
        assert!(hud::hover_text(&sim, &view).contains(&title));
        let has = |what: &str| lines.iter().filter(|l| l.1.contains(what)).count();
        assert_eq!(has("Died: "), 1, "{lines:?}");
        assert_eq!(has("Cause: "), 1, "{lines:?}");
        assert!(many.contains(&has(", here now")), "{lines:?}");
        let (id, _) = world
            .mourners_of(world.buried_at(grave).expect("taken"))
            .next()
            .expect("mourned");
        let c = world.citizens().get(id).expect("lives");
        let says = format!("Mourning at {}'s grave", dead.name());
        assert_eq!(hud::doing(world, id, c), says);
    }
}

#[test]
fn an_empty_coffin_says_when_it_stands_outside_a_tomb() {
    let sim = hall();
    let says = |p: Pos| hud::hover_text(&sim, &view_on(&sim.world, p)).contains("not in a tomb");
    assert_eq!(EMPTY.map(says), [false, true]);
    assert!(![FAMILY, ALONE, PLAIN].into_iter().any(says));
    assert!(!matches!(
        view_on(&sim.world, EMPTY[0]).site_page,
        Some(SitePage::Grave(_))
    ));
}

/// Puts food and drink where the fort began every few days, so that a fort
/// left to itself does not starve before the count is done.
pub(super) fn feed(world: &mut World, tick: u32) {
    if !tick.is_multiple_of(1000) {
        return;
    }
    let (sx, sy, _) = world.map().size();
    for (i, goods) in [material::FOOD, material::DRINK].into_iter().enumerate() {
        world.submit(Command::AddGoods {
            at: Pos::new(sx / 2 + i as i32, sy / 2, SURFACE),
            material: goods,
            amount: world.citizens().len() as u16 * 5,
        });
    }
}

/// A fort that has run itself for some days.
pub(super) fn grown(seed: u64, ticks: u32) -> World {
    let mut sim = crate::new_sim(seed, crate::AREA);
    let world = &mut sim.world;
    world.submit(Command::SetAutoPreset {
        preset: sim::Preset::FullAuto,
    });
    for n in (20..).step_by(20) {
        world.fill_for_tests(n);
        if View::adults(world).len() >= 40 {
            break;
        }
        assert!(n < 400, "too few people");
    }
    for tick in 0..ticks {
        feed(world, tick);
        world.step();
    }
    println!("seed {seed}: {} living", world.citizens().len());
    World::load_bytes(&world.save_bytes()).expect("loads")
}

fn top(world: &World, x: i32, y: i32) -> Option<Pos> {
    let mut column = (0..world.map().size().2).rev().map(|z| Pos::new(x, y, z));
    column.find(|&p| world.map().walkable(p))
}

/// Orders a wide level dug out below the fort, more than it gets done in
/// two seasons, with stairs down to it that leave every way open.
fn dig_much(world: &mut World) -> Vec<Pos> {
    let (sx, sy, _) = world.map().size();
    let middle =
        (sx / 2 - 30..sx / 2 + 30).flat_map(|x| (sy / 2 - 30..sy / 2 + 30).map(move |y| (x, y)));
    let tops: Vec<Pos> = middle.filter_map(|(x, y)| top(world, x, y)).collect();
    let z = tops.iter().map(|p| p.z).min().expect("ground") - 8;
    let mut order = |p: Pos, kind| {
        world.submit(Command::Designate {
            area: Area::single(p),
            order: sim::DigOrder::new(kind),
        });
    };
    for p in tops.iter().filter(|p| p.x % 10 == 0 && p.y % 10 == 0) {
        for z in z..=p.z {
            order(Pos::new(p.x, p.y, z), sim::DigKind::Stair);
        }
    }
    let level: Vec<Pos> = tops.iter().map(|p| Pos::new(p.x, p.y, z)).collect();
    for &p in &level {
        if p.x % 10 != 0 || p.y % 10 != 0 {
            order(p, sim::DigKind::Floor);
        }
    }
    level
}

/// The ground in the middle of the map, `n` places a little apart.
fn plots(world: &World, n: usize) -> Vec<Pos> {
    let (sx, sy, _) = world.map().size();
    let (x, y) = (sx / 2 + 10, sy / 2 + 10);
    let free = |p: &Pos| {
        world.zone_at(*p).is_none()
            && !world.furniture().contains_key(p)
            && !world.graves().contains_key(p)
    };
    (0..200)
        .filter_map(|i| top(world, x + 2 * (i % 10), y + 2 * (i / 10)))
        .filter(free)
        .take(n)
        .collect()
}

fn into_tomb(world: &mut World, cid: CitizenId, p: Pos) {
    world.submit(Command::SetZone {
        area: Area::single(p),
        zone: Some(ZoneKind::Tomb),
    });
    world.apply_pending();
    world.die_for_tests(cid, p);
}

fn again(world: &World, visits: bool) -> World {
    let mut w = World::load_bytes(&world.save_bytes()).expect("loads");
    if !visits {
        w.stop_mourning_for_tests();
    }
    w
}

#[test]
#[ignore = "times ticks, for a release build on a quiet machine"]
fn cost_of_thirty_graves() {
    let mut world = grown(1, 30_000);
    let mid = world.citizens().iter().next().expect("one").1.pos;
    let of = families(&world, 2);
    assert!(of.len() >= 30, "{} families", of.len());
    for ((dead, kin), grave) in of.into_iter().zip(plots(&world, 30)) {
        for p in kin.into_iter().take(2) {
            world.settle_for_tests(p, mid);
        }
        let id = world.settle_for_tests(dead, mid);
        into_tomb(&mut world, id, grave);
    }
    let dead: Vec<PersonId> = world.graves().values().copied().collect();
    let mourners: usize = dead.iter().map(|&d| world.mourners_of(d).count()).sum();
    println!(
        "{} living, {} graves, {mourners} ties",
        world.citizens().len(),
        dead.len()
    );
    let mut forts = [again(&world, false), again(&world, true)];
    let mut took = [const { Vec::new() }; 2];
    let mut stood = 0;
    for round in 0..80 {
        for (world, took) in forts.iter_mut().zip(&mut took) {
            for tick in 0..500 {
                feed(world, round * 500 + tick);
                let from = std::time::Instant::now();
                world.step();
                took.push(from.elapsed().as_secs_f64() * 1e6);
            }
        }
        let w = &forts[1];
        stood += w
            .citizens()
            .iter()
            .filter(|(id, _)| w.mourning_for(*id).is_some())
            .count();
    }
    println!("mourning in 80 looks: {stood}");
    for (name, took) in ["no visits", "visits"].into_iter().zip(&mut took) {
        let first = super::body_shots::told(&mut took[..5000].to_vec());
        println!("{name}: first 5000 ticks us {first}");
        println!("{name}: tick us {}", super::body_shots::told(took));
    }
}

/// What a fort brings forth in two seasons after ten of its people died.
#[test]
#[ignore = "runs twelve forts, for a release build"]
fn output_after_ten_deaths() {
    let mut sums = [[0i64; 4]; 2];
    for seed in 1..=9 {
        let mut world = grown(seed, 30_000);
        let all = View::adults(&world);
        if all.len() < 40 {
            continue;
        }
        let dead: Vec<CitizenId> = all.iter().copied().step_by(3).take(10).collect();
        let places = plots(&world, dead.len());
        for (id, p) in dead.into_iter().zip(places) {
            into_tomb(&mut world, id, p);
        }
        world.step();
        let ground = dig_much(&mut world);
        world.step();
        let was: Vec<_> = ground.iter().map(|&p| world.map().get(p)).collect();
        // A few starts a little apart, since one small change sends a whole
        // fort another way.
        for run in 0..8 {
            let visits = run % 2 == 1;
            if run > 0 && !visits {
                (0..37).for_each(|_| world.step());
            }
            let mut w = again(&world, visits);
            let before = w.wealth() as i64;
            let (mut work, mut mourned) = (0i64, 0i64);
            for tick in 0..20_000 {
                feed(&mut w, tick);
                w.step();
                for (id, c) in w.citizens().iter() {
                    let busy = c.job.is_some()
                        || c.haul.is_some()
                        || c.build.is_some()
                        || c.craft.is_some()
                        || c.fell.is_some()
                        || c.farm.is_some()
                        || c.forage.is_some()
                        || c.hunt.is_some();
                    work += i64::from(busy);
                    mourned += i64::from(w.mourning_for(id).is_some());
                }
            }
            let gained = w.wealth() as i64 - before;
            let now = ground.iter().map(|&p| w.map().get(p));
            let dug = now.zip(&was).filter(|(a, b)| a != *b).count() as i64;
            println!(
                "seed {seed} visits {visits}: dug {dug} of {}, wealth +{gained}, work {work}, mourning {mourned}, living {}",
                ground.len(),
                w.citizens().len()
            );
            for (sum, n) in sums[usize::from(visits)]
                .iter_mut()
                .zip([dug, gained, work, mourned])
            {
                *sum += n;
            }
        }
    }
    println!("without {:?} with {:?}", sums[0], sums[1]);
}
