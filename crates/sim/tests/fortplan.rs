//! The fort plan fits flat rock, and its parts do what its counts say.

use sim::fortplan::{self, BAND_BOTTOM, BAND_TOP, Use};
use sim::{CHUNK, Command, Map, Pos, Preset, Priority, Rng, World};

const SURFACE: i32 = 20;
/// Index of the surface site phase; the entry comes first.
const SITE: usize = 1;

/// Flat ground at `SURFACE` over rock, 48 tiles a side, sky above.
fn ground() -> (World, Pos) {
    let mut map = Map::layered(3, 3, 2, SURFACE, &mut Rng::new(3));
    map.reveal_from([Pos::new(CHUNK, CHUNK, SURFACE)]);
    let mut w = World::new(map);
    w.set_migration(false);
    w.submit(Command::SetAutoPreset {
        preset: Preset::Manual,
    });
    w.submit(Command::SpawnCitizen {
        at: Pos::new(CHUNK, CHUNK, SURFACE),
    });
    w.step();
    (w, Pos::new(4, 4, SURFACE))
}

#[test]
fn every_part_fits_flat_rock() {
    let (w, at) = ground();
    for (i, phase) in fortplan::plan()
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != SITE)
    {
        for part in &phase.parts {
            let plan = w.plan_stamp(&part.stamp, part.anchor(at));
            assert_eq!(plan.refused(), &[], "phase {i} {}", part.name);
            let digs = plan.steps().iter().filter(|(_, c)| c.dig.is_some()).count();
            let want = part.cells().filter(|(_, c)| c.dig.is_some()).count();
            assert!(
                digs + 1 >= want && digs <= want + 2,
                "phase {i} {}: {digs} of {want}",
                part.name
            );
        }
    }
}

#[test]
fn phases_are_placed_by_the_commands_they_make() {
    let (mut w, at) = ground();
    let phase = &fortplan::plan()[0];
    let mut dug = std::collections::BTreeSet::new();
    for part in phase.parts.iter().filter(|p| p.wave == 0) {
        let anchor = part.anchor(at);
        for (p, c) in w.plan_stamp(&part.stamp, anchor).steps() {
            if c.dig.is_some() {
                dug.insert(*p);
            }
        }
        w.submit(Command::PlaceStamp {
            stamp: part.stamp.clone(),
            at: anchor,
            priority: Priority::DEFAULT,
            blueprint: false,
            owner: None,
            material: None,
        });
    }
    w.step();
    assert!(dug.len() > 50);
    assert_eq!(w.jobs().len(), dug.len());
}

#[test]
fn stone_is_dug_in_the_band_and_beds_reach_250() {
    let plan = fortplan::plan();
    let stats: Vec<_> = plan.iter().map(|p| p.stats()).collect();
    for (i, s) in stats.iter().enumerate().filter(|(i, _)| *i != SITE) {
        assert!(s.stone > 0, "phase {i}");
        assert!(
            s.levels.iter().all(|&z| (BAND_BOTTOM..=0).contains(&z)),
            "phase {i}"
        );
    }
    assert_eq!(stats[SITE].stone, 0);
    let dorm: usize = plan
        .iter()
        .flat_map(|p| p.parts.iter())
        .flat_map(|p| p.uses.iter().map(move |(k, u)| (p, k, u)))
        .filter(|(p, k, u)| {
            matches!(u, Use::Dorm | Use::Barracks | Use::Bedroom)
                && p.cells()
                    .any(|(at, c)| at == **k && c.furniture == Some(sim::Furniture::Bed))
        })
        .count();
    assert!(dorm >= 250, "{dorm} beds");
    let first_stone = BAND_TOP;
    assert!(stats[0].levels.contains(&first_stone));
}

#[test]
fn guilds_cover_every_labor_but_hauling() {
    let plan = fortplan::plan();
    let halls = plan[4]
        .parts
        .iter()
        .filter(|p| p.uses.values().any(|u| *u == Use::Guild))
        .count();
    assert_eq!(halls, 10);
}

#[test]
fn entry_comes_first_and_the_site_is_small() {
    let plan = fortplan::plan();
    assert!(plan[0].name.contains("Entry"));
    assert!(plan[0].stats().beds > 0 && plan[0].stats().benches > 0);
    let later: usize = plan[2..].iter().map(|p| p.stats().dig).sum();
    assert!(plan[SITE].stats().dig < later);
}

#[test]
fn core_has_a_well_and_the_last_level_is_private_rooms() {
    let plan = fortplan::plan();
    let well = plan[2]
        .parts
        .iter()
        .flat_map(|p| p.cells())
        .filter(|(_, c)| c.furniture == Some(sim::Furniture::Well))
        .count();
    assert_eq!(well, 1);
    let doors: usize = plan[6]
        .parts
        .iter()
        .flat_map(|p| p.cells())
        .filter(|(_, c)| c.door)
        .count();
    let beds = plan[6].stats().beds;
    assert_eq!((doors, beds), (48, 48));
}

#[test]
fn two_stair_cores_keep_walks_short() {
    let walk = fortplan::longest_bed_walk().expect("every bed reaches a dining hall");
    assert!(walk <= 40, "{walk}");
}
