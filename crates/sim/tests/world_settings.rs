//! World settings: the counts a new world is made with (see 02).

use sim::{Atlas, Folk, SettlementKind, WorldSettings};

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Everything the settings could touch, as one number.
fn fingerprint(atlas: &Atlas) -> u64 {
    fnv(&format!(
        "{:?}|{:?}|{:?}|{:?}|{}|{}",
        atlas.regions(),
        atlas.settlements,
        atlas.factions,
        atlas.people.lore.beasts,
        atlas.people.history.len(),
        atlas.people.living().len(),
    ))
}

const SEEDS: [u64; 3] = [1, 2, 3];
const BASELINE: [u64; 3] = [
    16540121014953592981,
    13740754886632061862,
    10420604219465980665,
];

fn made(seed: u64, settings: WorldSettings) -> Atlas {
    let land = Atlas::generate_land_with(seed, 65, settings);
    Atlas::run_history(land, seed + 10, 125)
}

fn count(atlas: &Atlas, kind: SettlementKind) -> usize {
    atlas.settlements.iter().filter(|s| s.kind == kind).count()
}

#[test]
fn default_settings_make_the_world_worldgen_always_made() {
    for (seed, want) in SEEDS.into_iter().zip(BASELINE) {
        let plain = Atlas::generate_with(seed, seed + 10, 65, 125);
        assert_eq!(fingerprint(&plain), want, "seed {seed} changed");
        assert_eq!(fingerprint(&made(seed, WorldSettings::default())), want);
    }
}

fn volcanoes(atlas: &Atlas) -> usize {
    atlas.regions().iter().filter(|r| r.volcano).count()
}

#[test]
fn asked_for_warrens_stand_at_year_zero() {
    for seed in SEEDS {
        for asked in [1u8, 3, 6] {
            let land = Atlas::generate_land_with(
                seed,
                129,
                WorldSettings {
                    warrens: Some(asked),
                    ..WorldSettings::default()
                },
            );
            assert_eq!(count(&land, SettlementKind::Warren), usize::from(asked));
        }
    }
}

#[test]
fn asked_for_volcanoes_are_raised() {
    for seed in SEEDS {
        for asked in [1u8, 2, 4] {
            let land = Atlas::generate_land_with(
                seed,
                129,
                WorldSettings {
                    volcanoes: Some(asked),
                    ..WorldSettings::default()
                },
            );
            assert_eq!(volcanoes(&land), usize::from(asked), "seed {seed}");
        }
    }
}

#[test]
fn asked_for_beasts_wake_over_the_years() {
    for seed in SEEDS {
        let few = made(
            seed,
            WorldSettings {
                beasts: Some(0),
                ..WorldSettings::default()
            },
        );
        assert!(few.people.lore.beasts.is_empty());
        let some = made(
            seed,
            WorldSettings {
                beasts: Some(50),
                ..WorldSettings::default()
            },
        );
        let usual = made(seed, WorldSettings::default());
        let woke = |a: &Atlas| {
            let kind = sim::BeastKind::Demon;
            a.people
                .lore
                .beasts
                .iter()
                .filter(|b| b.kind != kind)
                .count()
        };
        assert!(woke(&some) > 0 && woke(&some) < woke(&usual));
        assert!(woke(&some) <= 50);
    }
}

#[test]
fn a_smaller_goblin_room_means_fewer_goblins() {
    let goblins = |room: Option<u16>| {
        let atlas = made(
            2,
            WorldSettings {
                warren_room: room,
                ..WorldSettings::default()
            },
        );
        atlas
            .people
            .living()
            .into_iter()
            .filter(|&id| atlas.people.get(id).folk == Folk::Goblin)
            .count()
    };
    let (tight, usual, wide) = (goblins(Some(10)), goblins(None), goblins(Some(300)));
    assert!(tight < usual, "{tight} < {usual}");
    assert!(usual < wide, "{usual} < {wide}");
}

#[test]
fn the_same_settings_make_the_same_world_and_are_saved_with_it() {
    let settings = WorldSettings {
        warrens: Some(4),
        volcanoes: Some(3),
        beasts: Some(6),
        warren_room: Some(40),
    };
    let a = made(5, settings);
    assert_eq!(fingerprint(&a), fingerprint(&made(5, settings)));
    assert_eq!(
        Atlas::load_bytes(&a.save_bytes()).unwrap().settings,
        settings
    );
}

fn goblins(atlas: &Atlas) -> usize {
    atlas
        .people
        .living()
        .into_iter()
        .filter(|&id| atlas.people.get(id).folk == Folk::Goblin)
        .count()
}

fn warrens_at_year_zero(land: &Atlas) -> usize {
    count(land, SettlementKind::Warren)
}

#[test]
fn the_goblin_total_never_passes_the_warrens_times_their_room() {
    for room in [25u16, 50, 100] {
        for seed in 1..=4u64 {
            let settings = WorldSettings {
                warren_room: Some(room),
                ..WorldSettings::default()
            };
            let land = Atlas::generate_land_with(seed, 65, settings);
            let cap = warrens_at_year_zero(&land) * usize::from(room);
            let mut run = sim::Worldgen::start(land, seed + 10);
            assert_eq!(run.atlas().people.goblin_cap, Some(cap));
            let mut last = goblins(run.atlas());
            let start = last;
            while run.year() < 250 {
                run.step();
                let n = goblins(run.atlas());
                assert!(n <= cap.max(start), "seed {seed} room {room}: {n} > {cap}");
                assert!(n <= last || last < cap, "grew past the cap: {last} to {n}");
                last = n;
            }
        }
    }
}

#[test]
fn camps_still_form_under_the_cap() {
    let settings = WorldSettings {
        warrens: Some(3),
        warren_room: Some(300),
        ..WorldSettings::default()
    };
    let formed = (1..=6u64).any(|seed| {
        let atlas = Atlas::run_history(
            Atlas::generate_land_with(seed, 65, settings),
            seed + 10,
            250,
        );
        count(&atlas, SettlementKind::Camp) > 0
    });
    assert!(formed);
}
