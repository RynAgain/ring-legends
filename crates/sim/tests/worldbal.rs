//! World balance: bound beasts, goblin lines, warren hostility, borders.

use sim::{
    ATLAS_SIZES, Atlas, Folk, Happened, ORCS_PER_MAN_OR_ELF, SettlementKind, WILD_PER_MAN_OR_ELF,
    Worldgen,
};

fn world(seed: u64, size: u32, years: i32) -> Atlas {
    Atlas::generate_with(seed, seed, size, years)
}

#[test]
fn a_world_holds_nearly_two_hundred_beasts_and_twenty_to_fifty_roam_the_surface() {
    for (size, seeds) in [(ATLAS_SIZES[0], 1..6), (ATLAS_SIZES[1], 1..4)] {
        for seed in seeds {
            let atlas = world(seed, size, 250);
            // 200 slots; Men towns spread at year 0 can leave a slot no lair.
            let beasts = &atlas.people.lore.beasts;
            let loose = beasts.iter().filter(|b| b.loose()).count();
            assert!(
                beasts.len() >= 195,
                "size {size} seed {seed}: {}",
                beasts.len()
            );
            assert!(
                (20..=50).contains(&loose),
                "size {size} seed {seed}: {loose}"
            );
            for b in beasts.iter().filter(|b| !b.loose()) {
                assert!((2..=3).contains(&b.layer));
            }
        }
    }
}

#[test]
fn history_breaks_into_caverns_regularly_and_each_frees_a_beast() {
    for seed in 1..5 {
        let atlas = world(seed, ATLAS_SIZES[0], 250);
        let breaks: Vec<(i32, u16)> = atlas
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::CavernBroken { beast, .. } => Some((e.year, beast)),
                _ => None,
            })
            .collect();
        assert!(
            (3..=20).contains(&breaks.len()),
            "seed {seed}: {}",
            breaks.len()
        );
        for (year, beast) in breaks {
            let b = &atlas.people.lore.beasts[usize::from(beast)];
            assert_eq!(b.freed, Some(year));
            assert!(b.loose() && b.layer > 0);
        }
        let freed = atlas
            .people
            .lore
            .beasts
            .iter()
            .filter(|b| b.freed.is_some());
        assert!(freed.count() >= 3);
    }
}

#[test]
fn a_bound_beast_never_ravages() {
    for seed in 1..5 {
        let atlas = world(seed, ATLAS_SIZES[1], 200);
        for e in atlas.people.history.entries() {
            if let Happened::BeastRavaged { beast, .. } = e.what {
                let b = &atlas.people.lore.beasts[usize::from(beast)];
                assert!(b.loose(), "{} ravaged from its cavern", b.title());
            }
        }
        for b in atlas.people.lore.beasts.iter().filter(|b| !b.loose()) {
            assert_eq!(b.kills, 0);
        }
    }
}

#[test]
fn a_slain_demon_ends_births_for_its_warren_wherever_the_line_lives() {
    let mut slain_worlds = 0;
    for seed in 1..9 {
        let atlas = world(seed, ATLAS_SIZES[1], 250);
        let reg = &atlas.people;
        for &line in &reg.stilled {
            slain_worlds += 1;
            let demon = (0..reg.len() as sim::PersonId)
                .map(|i| reg.get(i))
                .find(|p| p.demon && p.warren == Some(line))
                .unwrap();
            let (died, _) = demon.gone.expect("a stilled line has a dead demon");
            for i in 0..reg.len() as sim::PersonId {
                let p = reg.get(i);
                if p.warren == Some(line) && !p.demon {
                    assert!(p.born <= died, "{} born after the demon fell", p.name());
                }
            }
        }
        for i in 0..reg.len() as sim::PersonId {
            let p = reg.get(i);
            if p.demon && p.gone.is_some() {
                assert!(reg.stilled.contains(&p.warren.unwrap()));
            }
        }
    }
    assert!(slain_worlds > 0, "some hunt kills a demon king");
}

#[test]
fn no_peace_is_made_with_a_warren_while_its_demon_lives() {
    for seed in 1..7 {
        let atlas = world(seed, ATLAS_SIZES[1], 250);
        let warren = |f: u16| atlas.factions[usize::from(f)].is_warren();
        for e in atlas.people.history.entries() {
            if let Happened::PeaceMade { a, b } | Happened::PeaceOver { a, b, .. } = e.what
                && warren(a) != warren(b)
            {
                let (w, _) = if warren(a) { (a, b) } else { (b, a) };
                assert!(
                    atlas.people.stilled.contains(&w),
                    "peace with a warren whose demon lives"
                );
            }
        }
        for a in 0..atlas.factions.len() as u16 {
            for b in 0..atlas.factions.len() as u16 {
                if a != b && warren(a) != warren(b) {
                    let ruler = atlas.factions[usize::from(if warren(a) { a } else { b })].ruler;
                    if ruler
                        .is_some_and(|r| atlas.people.get(r).demon && atlas.people.get(r).alive())
                    {
                        assert!(atlas.relations.get(a, b) <= -60, "{a} {b}");
                    }
                }
            }
        }
    }
}

#[test]
fn goblins_no_longer_outgrow_every_other_folk() {
    let mut biggest = 0;
    let mut worlds = 0;
    for seed in 1..7 {
        let atlas = world(seed, ATLAS_SIZES[1], 250);
        let by = atlas.people.living_by_folk();
        let goblins = by[4];
        let most_other = by[..4].iter().copied().max().unwrap();
        biggest += u32::from(goblins > most_other);
        worlds += 1;
        assert!(goblins < 1000, "seed {seed}: {goblins} goblins");
    }
    assert!(biggest < worlds, "goblins top every world");
}

#[test]
fn borders_cover_every_place_and_move_as_the_years_pass() {
    let mut run = sim::Worldgen::start(Atlas::generate_land(2, ATLAS_SIZES[1]), 2);
    let first = run.atlas().territory.clone();
    assert_eq!(first.len(), (run.atlas().size * run.atlas().size) as usize);
    let stamp = run.atlas().map_stamp();
    for _ in 0..120 {
        run.step();
    }
    let atlas = run.atlas();
    assert_ne!(atlas.territory, first, "borders moved");
    assert_ne!(atlas.map_stamp(), stamp);
    for (f, faction) in atlas.factions.iter().enumerate() {
        for &t in &faction.towns {
            let s = &atlas.settlements[usize::from(t)];
            assert!(atlas.owner_at(s.x, s.y).is_some());
        }
        assert_eq!(
            atlas.land_of(f as u16),
            atlas
                .territory
                .iter()
                .filter(|&&o| o == Some(f as u16))
                .count()
        );
        if !faction.towns.is_empty() {
            assert!(atlas.land_of(f as u16) > 0);
        }
    }
    let again = run.atlas().clone();
    let mut redone = again.clone();
    redone.claim_territory();
    assert_eq!(
        redone.territory, again.territory,
        "borders follow the world"
    );
    let towns = atlas
        .settlements
        .iter()
        .filter(|s| s.kind == SettlementKind::Town)
        .count();
    assert!(towns > 0 && atlas.people.living_by_folk()[0] > 0 && Folk::Men.birth_chance() > 0.0);
}

#[test]
fn half_elves_are_common_in_a_history_and_counted_on_their_own_line() {
    let line = sim::GRAPHED_FOLK
        .iter()
        .position(|&f| f == Folk::HalfElf)
        .expect("the population chart follows half-elves");
    let (mut total, worlds) = (0, 8);
    for seed in 1..=worlds {
        let atlas = world(seed, ATLAS_SIZES[0], 250);
        let counted = atlas.people.living_by_folk()[line];
        let living = atlas
            .people
            .living()
            .into_iter()
            .filter(|&id| atlas.people.get(id).folk == Folk::HalfElf)
            .count() as u32;
        assert_eq!(counted, living, "seed {seed}");
        assert!(counted > 0, "seed {seed} has no half-elves");
        total += counted;
    }
    assert!(
        total >= 30 * worlds as u32,
        "{total} half-elves in {worlds} worlds"
    );
}

/// Living Men and Elves, wildblood (all stocks) and Orcs.
fn kin_wild_orcs(atlas: &Atlas) -> (u32, u32, u32) {
    let (mut kin, mut wild, mut orcs) = (0, 0, 0);
    for id in atlas.people.living() {
        match atlas.people.get(id).folk {
            Folk::Men | Folk::Elf => kin += 1,
            Folk::Orc => orcs += 1,
            f if f.is_wildblood() => wild += 1,
            _ => {}
        }
    }
    (kin, wild, orcs)
}

/// Births stop at the cap. Genesis is not trimmed, so a world with many
/// wildblood towns can start over it; nothing kills a wildblood or an orc when
/// men and elves die off either, and a war later in the same year can take a few
/// of them after the births were counted: a count may stand over the cap
/// in a year, but then only by a twentieth, or without having grown.
#[test]
fn wildbloods_and_orcs_never_grow_past_their_caps_in_any_year() {
    let cap = |ratio: f32, kin: u32| (ratio * kin as f32 * 1.05) as u32;
    let (mut wild_seen, mut orcs_seen) = (0, 0);
    for seed in 1..=7 {
        let mut run = Worldgen::start(Atlas::generate_land(seed, ATLAS_SIZES[1]), seed);
        let (_, mut was_wild, mut was_orcs) = kin_wild_orcs(run.atlas());
        for year in 0..250 {
            let (kin, wild, orcs) = kin_wild_orcs(run.atlas());
            assert!(
                wild <= cap(WILD_PER_MAN_OR_ELF, kin) || wild <= was_wild,
                "seed {seed} year {year}: {wild} wild (was {was_wild}), {kin} kin"
            );
            assert!(
                orcs <= cap(ORCS_PER_MAN_OR_ELF, kin) || orcs <= was_orcs,
                "seed {seed} year {year}: {orcs} orcs (was {was_orcs}), {kin} kin"
            );
            (was_wild, was_orcs) = (wild, orcs);
            wild_seen = wild_seen.max(wild);
            orcs_seen = orcs_seen.max(orcs);
            run.step();
        }
    }
    assert!(wild_seen > 50 && orcs_seen > 50, "{wild_seen} {orcs_seen}");
}
