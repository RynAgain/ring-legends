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
    4213194036262718192,
    15091942067711846940,
    2557253383919241147,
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
        let many = made(
            seed,
            WorldSettings {
                beasts: Some(12),
                ..WorldSettings::default()
            },
        );
        let usual = made(seed, WorldSettings::default());
        assert!(many.people.lore.beasts.len() > usual.people.lore.beasts.len());
        assert!(many.people.lore.beasts.len() <= 12);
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
