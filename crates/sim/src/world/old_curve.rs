//! Loading saves made on the old skill curve.

use super::*;
use crate::save::{HEADER, MAGIC, OLD_CURVE_VERSION};
use crate::{Command, Kit, Labors, LoadError, Map, Mission, MissionKind, Pos, Rng};

fn world_with_experience() -> World {
    let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
    w.set_migration(false);
    w.submit(Command::SpawnCitizen {
        at: Pos::new(4, 4, 10),
    });
    w.apply_pending();
    let (id, _) = w.citizens().iter().next().expect("spawned");
    let c = w.citizens.get_mut(id).expect("live");
    c.skills.teach(Labors::MINING, 4, 4);
    for _ in 0..50 {
        c.skills.practice(Labors::MINING);
    }
    let skills = c.skills;
    w.missions.push(Mission {
        party: 0,
        town: 0,
        kind: MissionKind::Raid,
        squad: String::new(),
        strength: 0,
        kit: vec![Kit {
            person: 0,
            worn: Vec::new(),
            skills,
        }],
        fought: false,
        won: false,
        stay_left: 0,
        fallen: 0,
        loot: 0,
        captive: None,
        wounded: Vec::new(),
    });
    w
}

#[test]
fn an_old_curve_save_loads_with_its_levels_and_share_of_the_next() {
    let old = world_with_experience();
    let mut bytes = old.save_bytes();
    // An old save has neither of the two empty sets at the end.
    bytes.truncate(bytes.len() - 2);
    bytes[MAGIC.len()..HEADER].copy_from_slice(&OLD_CURVE_VERSION.to_le_bytes());
    let loaded = World::load_bytes(&bytes).expect("an old curve save loads");
    let mut want = old.citizens().iter().next().expect("one").1.skills;
    want.rescale_labor_experience();
    let got = loaded.citizens().iter().next().expect("one").1.skills;
    assert_eq!(got, want);
    assert_eq!(got.level(Labors::MINING), 4);
    assert_eq!(loaded.missions[0].kit[0].skills, want, "those away too");

    let again = World::load_bytes(&old.save_bytes()).expect("a current save loads");
    assert_eq!(again.state_hash(), old.state_hash(), "and is left alone");
}

#[test]
fn saves_older_than_the_old_curve_are_refused() {
    let mut bytes = world_with_experience().save_bytes();
    bytes[MAGIC.len()..HEADER].copy_from_slice(&(OLD_CURVE_VERSION - 1).to_le_bytes());
    assert_eq!(
        World::load_bytes(&bytes).err(),
        Some(LoadError::Version(OLD_CURVE_VERSION - 1))
    );
}

#[test]
fn trade_gates_moved_with_the_curve() {
    assert_eq!(GIANT_TAMER_LEVEL, 5);
    assert_eq!(crate::SKILLED_LEVEL, 7);
    assert_eq!(guilds::BOOK_LEVEL_CAP, 12);
    assert_eq!(crate::FOUNDATION_LEVEL, 10);
    assert_eq!(HAULING_STRIDE_LEVEL, 12);
}
