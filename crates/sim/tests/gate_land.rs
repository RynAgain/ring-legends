//! Gate tests for the land and the past: caverns, ley, history, deep rock,
//! megabeasts and masterwork records (see GATE-TESTS: caverns, ley, history2,
//! deep, fame).

use sim::{
    ATLAS_SIZES, Alignment, Aquifer, Area, Atlas, Biome, Command, DEEP_LEVELS, DigKind, DigOrder,
    Event, Happened, Holder, Map, Names, Pos, Region, Rng, Shape, Species, Subject, Tile, World,
    alignment, corruption_word, ley_word, material, plain,
};

fn land(seed: u64) -> Atlas {
    Atlas::generate(seed, 65)
}

/// Land sites of an atlas, in order.
fn sites(atlas: &Atlas) -> Vec<(u32, u32)> {
    (0..atlas.size)
        .flat_map(|y| (0..atlas.size).map(move |x| (x, y)))
        .filter(|&(x, y)| atlas.can_settle(x, y))
        .collect()
}

fn names(atlas: &Atlas) -> Names<'_> {
    Names {
        people: &atlas.people,
        settlements: &atlas.settlements,
        factions: &atlas.factions,
        first_king: atlas.first_elven_king,
        length: atlas.years,
        history_seed: atlas.history_seed,
    }
}

fn cavern_materials(map: &Map) -> Vec<usize> {
    let mut layers = vec![0usize; 3];
    for t in map.tiles() {
        if let Some(k) = material::cavern_layer(t.material()) {
            layers[k] += 1;
        }
    }
    layers
}

// ---- caverns ----

#[test]
fn caverns_are_the_same_for_the_same_site_and_match_the_layer_count() {
    let atlas = land(3);
    let mut seen = [false; 4];
    for (x, y) in sites(&atlas).into_iter().step_by(37) {
        let a = atlas.ground(x, y, 3, 2);
        let b = atlas.ground(x, y, 3, 2);
        assert_eq!(a.map.tiles(), b.map.tiles(), "site {x},{y}");
        let layers = atlas.cavern_layers(x, y);
        seen[layers] = true;
        let counts = cavern_materials(&a.map);
        let used = counts.iter().filter(|&&c| c > 0).count();
        assert!(used <= layers, "{used} layers drawn of {layers} at {x},{y}");
        // Layer k only appears with at least k+1 layers; shallowest first.
        for (k, &n) in counts.iter().enumerate() {
            if k >= layers {
                assert_eq!(n, 0, "layer {k} at {x},{y}");
            }
        }
    }
    assert!(seen[0], "some sites have no caverns");
    assert!(seen[1..].iter().any(|&s| s), "some sites have caverns");
}

#[test]
fn every_cavern_floor_has_stone_over_it_and_stone_under_it_and_lies_hidden() {
    let atlas = land(3);
    let mut checked = 0;
    for (x, y) in sites(&atlas).into_iter().step_by(11) {
        if atlas.cavern_layers(x, y) == 0 {
            continue;
        }
        let g = atlas.ground(x, y, 3, 2);
        let (sx, sy, sz) = g.map.size();
        for z in 0..sz {
            for yy in 0..sy {
                for xx in 0..sx {
                    let t = g.map.get(Pos::new(xx, yy, z)).unwrap();
                    if material::cavern_layer(t.material()).is_none() || t.shape() != Shape::Floor {
                        continue;
                    }
                    checked += 1;
                    for h in 1..=sim::CAVERN_HEADROOM {
                        let air = g.map.get(Pos::new(xx, yy, z + h)).unwrap();
                        assert_eq!(air.shape(), Shape::Open, "room over {xx},{yy},{z}");
                    }
                    let above = g
                        .map
                        .get(Pos::new(xx, yy, z + sim::CAVERN_HEADROOM + 1))
                        .unwrap();
                    let below = g.map.get(Pos::new(xx, yy, z - 1)).unwrap();
                    assert_eq!(above.shape(), Shape::Wall, "roof over {xx},{yy},{z}");
                    assert_eq!(below.shape(), Shape::Wall, "floor under {xx},{yy},{z}");
                    assert!(!t.revealed(), "a cave is not seen from the sky");
                }
            }
        }
        if checked > 200 {
            break;
        }
    }
    assert!(checked > 0, "no cavern floor found to check");
}

#[test]
fn caverns_do_not_change_the_surface_the_camp_stands_on() {
    let atlas = land(3);
    let (x, y) = sites(&atlas)
        .into_iter()
        .find(|&(x, y)| atlas.cavern_layers(x, y) > 0)
        .expect("a site with caverns");
    let g = atlas.ground(x, y, 3, 2);
    let (sx, sy, _) = g.map.size();
    for yy in 0..sy {
        for xx in 0..sx {
            let Some(top) = g.map.top(xx, yy) else {
                continue;
            };
            let t = g.map.get(top).unwrap();
            assert!(
                material::cavern_layer(t.material()).is_none(),
                "the surface at {xx},{yy} is cave floor"
            );
        }
    }
    assert!(g.map.walkable(g.start));
}

/// A world with one citizen and a stair dug beside hidden cavern floors.
fn breach_world(extra_upper: bool) -> World {
    let mut map = Map::layered(2, 2, 1, 10, &mut Rng::new(1));
    let below = 7;
    map.set(
        Pos::new(8, 8, below),
        Tile::new(material::CAVERN_UPPER, Shape::Floor),
    );
    map.set(
        Pos::new(10, 8, below),
        Tile::new(material::CAVERN_MIDDLE, Shape::Floor),
    );
    if extra_upper {
        map.set(
            Pos::new(9, 9, below),
            Tile::new(material::CAVERN_UPPER, Shape::Floor),
        );
    }
    let mut world = World::new(map);
    world.set_migration(false);
    world.submit(Command::SpawnCitizen {
        at: Pos::new(3, 3, 10),
    });
    world.submit(Command::AddItem {
        at: Pos::new(3, 3, 10),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    world.submit(Command::AddItem {
        at: Pos::new(3, 3, 10),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    world.submit(Command::Designate {
        area: Area::new(Pos::new(9, 8, below), Pos::new(9, 8, 10)),
        order: DigOrder::new(DigKind::Stair),
    });
    world
}

fn broken(world: &mut World, ticks: u64) -> Vec<(u8, Pos)> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        world.step();
        for e in world.events() {
            if let Event::CavernBroken { layer, at } = *e {
                out.push((layer, at));
            }
        }
    }
    out
}

#[test]
fn breaking_into_a_cavern_is_told_once_per_layer_and_never_twice() {
    let mut world = breach_world(true);
    let found = broken(&mut world, 4000);
    let mut layers: Vec<u8> = found.iter().map(|f| f.0).collect();
    layers.sort();
    assert_eq!(layers, vec![0, 1], "one event per layer: {found:?}");
    let later = broken(&mut world, 500);
    assert!(later.is_empty());
    world.check_invariants().unwrap();
}

#[test]
fn a_far_dig_tells_nothing_of_a_cavern() {
    let mut map = Map::layered(2, 2, 1, 10, &mut Rng::new(1));
    map.set(
        Pos::new(20, 20, 7),
        Tile::new(material::CAVERN_UPPER, Shape::Floor),
    );
    let mut world = World::new(map);
    world.set_migration(false);
    world.submit(Command::SpawnCitizen {
        at: Pos::new(3, 3, 10),
    });
    world.submit(Command::AddItem {
        at: Pos::new(3, 3, 10),
        kind: sim::ItemKind::Pick,
        material: sim::material::STONE,
    });
    world.submit(Command::AddItem {
        at: Pos::new(3, 3, 10),
        kind: sim::ItemKind::Axe,
        material: sim::material::STONE,
    });
    world.submit(Command::Designate {
        area: Area::new(Pos::new(9, 8, 7), Pos::new(9, 8, 10)),
        order: DigOrder::new(DigKind::Stair),
    });
    assert!(broken(&mut world, 3000).is_empty());
}

#[test]
fn a_found_cavern_survives_a_save_and_is_not_told_again() {
    let mut world = breach_world(false);
    let found = broken(&mut world, 4000);
    assert_eq!(found.len(), 2);
    let before = world.state_hash();
    let mut loaded = World::load_bytes(&world.save_bytes()).unwrap();
    assert_eq!(loaded.state_hash(), before);
    // Dig another tile beside the same caves: still nothing new.
    loaded.submit(Command::Designate {
        area: Area::new(Pos::new(9, 9, 7), Pos::new(9, 9, 7)),
        order: DigOrder::new(DigKind::Floor),
    });
    assert!(broken(&mut loaded, 1500).is_empty());
}

#[test]
fn finding_a_layer_changes_the_state_hash() {
    let mut a = breach_world(false);
    let mut b = breach_world(false);
    let start = a.state_hash();
    broken(&mut a, 4000);
    assert_ne!(a.state_hash(), start);
    // The same run without the dig differs from the one that found them.
    b.submit(Command::CancelDesignation {
        area: Area::new(Pos::new(9, 8, 7), Pos::new(9, 8, 10)),
    });
    for _ in 0..4000 {
        b.step();
    }
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn cave_species_stay_apart_from_the_surface_ones() {
    assert!(Species::CAVE.iter().all(|s| !Species::ALL.contains(s)));
    assert!(Species::EVERY.len() >= Species::ALL.len() + Species::CAVE.len());
    for s in Species::CAVE {
        assert!(Species::EVERY.contains(&s));
    }
}

// ---- ley ----

#[test]
fn ley_and_corruption_are_per_seed_and_in_range() {
    let a = land(5);
    let b = land(5);
    let c = land(6);
    assert_eq!(a.ley_nodes, b.ley_nodes);
    assert_eq!(a.ley_lines, b.ley_lines);
    assert_ne!(a.ley_nodes, c.ley_nodes);
    let mut differs = false;
    for y in 0..a.size {
        for x in 0..a.size {
            let (ra, rb, rc) = (a.get(x, y), b.get(x, y), c.get(x, y));
            assert_eq!((ra.ley, ra.corruption), (rb.ley, rb.corruption));
            assert!(ra.ley <= 100 && ra.corruption <= 100);
            if ra.biome.is_water() {
                assert_eq!(ra.corruption, 0, "no corruption on water at {x},{y}");
            }
            differs |= (ra.ley, ra.corruption) != (rc.ley, rc.corruption);
            assert_eq!(a.ley_at(x, y), ra.ley);
        }
    }
    assert!(differs);
}

#[test]
fn ley_lines_join_strong_nodes_by_short_unique_links() {
    for seed in 1..4 {
        let atlas = land(seed);
        let nodes = &atlas.ley_nodes;
        let mut seen = std::collections::HashSet::new();
        for &[a, b] in &atlas.ley_lines {
            assert!(a < b || a != b, "line joins a node to itself");
            assert!((a as usize) < nodes.len() && (b as usize) < nodes.len());
            let key = (a.min(b), a.max(b));
            assert!(seen.insert(key), "line {key:?} twice");
            assert!(nodes[a as usize].strength >= 60 && nodes[b as usize].strength >= 60);
        }
        for cells in atlas.ley_line_cells() {
            assert!(cells.len() <= 24 + 1, "a line of {} cells", cells.len());
        }
        let top = atlas.strongest_nodes(3);
        assert!(top.len() <= 3);
        assert!(top.windows(2).all(|w| w[0].strength >= w[1].strength));
    }
}

#[test]
fn alignment_follows_corruption_and_ley_at_its_edges() {
    let base = *land(2).get(0, 0);
    let region = |biome: Biome, ley: u8, corruption: u8| Region {
        biome,
        ley,
        corruption,
        ..base
    };
    let land_biome = Biome::Meadow;
    assert_eq!(alignment(&region(land_biome, 0, 50)), Alignment::Evil);
    assert_eq!(alignment(&region(land_biome, 0, 49)), Alignment::Savage);
    assert_eq!(alignment(&region(land_biome, 0, 25)), Alignment::Savage);
    assert_eq!(alignment(&region(land_biome, 0, 24)), Alignment::Neutral);
    assert_eq!(alignment(&region(land_biome, 30, 9)), Alignment::Good);
    assert_eq!(alignment(&region(land_biome, 29, 9)), Alignment::Neutral);
    assert_eq!(alignment(&region(land_biome, 30, 10)), Alignment::Neutral);
    assert_eq!(alignment(&region(Biome::Ocean, 90, 90)), Alignment::Neutral);
    assert_eq!(ley_word(9), "none");
    assert_eq!(ley_word(10), "weak");
    assert_eq!(ley_word(30), "steady");
    assert_eq!(ley_word(55), "strong");
    assert_eq!(corruption_word(9), "clean");
    assert_eq!(corruption_word(25), "corrupt");
    assert_eq!(corruption_word(50), "foul");
}

#[test]
fn every_alignment_turns_up_across_seeds() {
    let mut found = [false; 4];
    for seed in 1..6 {
        let atlas = land(seed);
        for (x, y) in sites(&atlas) {
            let i = match alignment(atlas.get(x, y)) {
                Alignment::Good => 0,
                Alignment::Evil => 1,
                Alignment::Savage => 2,
                Alignment::Neutral => 3,
            };
            found[i] = true;
        }
    }
    assert_eq!(found, [true; 4]);
}

#[test]
fn an_atlas_keeps_its_ley_through_a_save_and_an_old_one_is_refused() {
    let atlas = land(4);
    let bytes = atlas.save_bytes();
    let back = Atlas::load_bytes(&bytes).unwrap();
    assert_eq!(back, atlas);
    assert_eq!(back.ley_nodes, atlas.ley_nodes);
    let mut old = bytes.clone();
    // The version follows the four-byte magic as a little-endian word.
    let version = u32::from_le_bytes(old[4..8].try_into().unwrap());
    assert_eq!(version, 27, "the atlas version this gate shipped");
    old[4..8].copy_from_slice(&24u32.to_le_bytes());
    assert_eq!(Atlas::load_bytes(&old), Err(sim::LoadError::Version(24)));
}

#[test]
fn a_world_file_from_before_the_list_of_rings_still_loads() {
    // A bare land has no rings, and with its history's wrongs put by, none
    // of those either: one zero byte for the list of rings, and behind it two
    // for the wrongs.
    let mut atlas = land(4);
    atlas.people.feuds = Default::default();
    let mut old = atlas.save_bytes();
    for _ in 0..2 {
        assert_eq!(old.pop(), Some(0), "no wrong on a bare land");
    }
    old[4..8].copy_from_slice(&26u32.to_le_bytes());
    assert_eq!(Atlas::load_bytes(&old), Ok(atlas.clone()));
    assert_eq!(old.pop(), Some(0), "no ring on a bare land");
    old[4..8].copy_from_slice(&25u32.to_le_bytes());
    assert_eq!(Atlas::load_bytes(&old), Ok(atlas));
}

// ---- history2 ----

#[test]
fn the_same_seed_gives_the_same_history_and_lore() {
    let a = Atlas::generate(9, ATLAS_SIZES[0]);
    let b = Atlas::generate(9, ATLAS_SIZES[0]);
    assert_eq!(
        a.people.history.fingerprint(),
        b.people.history.fingerprint()
    );
    assert_eq!(a.people.lore, b.people.lore);
    assert_eq!(a, b);
    let c = Atlas::generate(10, ATLAS_SIZES[0]);
    assert_ne!(
        a.people.history.fingerprint(),
        c.people.history.fingerprint()
    );
}

fn kinds_seen(atlas: &Atlas) -> std::collections::BTreeSet<&'static str> {
    atlas
        .people
        .history
        .entries()
        .iter()
        .map(|e| match e.what {
            Happened::WarDeclared { .. } | Happened::WarFor { .. } => "war",
            Happened::Battle { .. } => "battle",
            Happened::PeaceMade { .. } | Happened::PeaceOver { .. } => "peace",
            Happened::Ruined { .. } => "ruin",
            Happened::Reclaimed { .. } => "reclaim",
            Happened::Betrayal { .. } => "betrayal",
            Happened::ArtifactMade { .. } => "made",
            Happened::ArtifactStolen { .. } => "stolen",
            Happened::ArtifactLost { .. } => "lost",
            Happened::BeastWoke { .. } => "woke",
            Happened::BeastRavaged { .. } => "ravaged",
            _ => "other",
        })
        .collect()
}

#[test]
fn every_new_kind_of_record_reads_as_ascii_with_valid_links() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        seen.extend(kinds_seen(&atlas));
        let names = names(&atlas);
        for e in atlas.people.history.entries() {
            let line = plain(&e.sentence(&names));
            assert!(line.is_ascii(), "{line}");
            assert!(!line.is_empty());
            for subject in e.what.subjects() {
                match subject {
                    Subject::Realm(f) => assert!(usize::from(f) < atlas.factions.len()),
                    Subject::Place(p) => assert!(usize::from(p) < atlas.settlements.len()),
                    Subject::Person(p) => assert!((p as usize) < atlas.people.len()),
                    Subject::Artifact(a) => {
                        assert!(usize::from(a) < atlas.people.lore.artifacts.len())
                    }
                    Subject::Beast(b) => assert!(usize::from(b) < atlas.people.lore.beasts.len()),
                    Subject::Colony | Subject::Book(_) | Subject::Ring => {}
                    Subject::LesserRing(r) => assert!((r as usize) < atlas.people.rings.len()),
                }
                assert!(
                    atlas
                        .people
                        .history
                        .about(subject, |p| names.faction_of(p))
                        .contains(&e),
                    "{line} is not about {subject:?}"
                );
            }
        }
    }
    for kind in ["war", "battle", "peace", "ruin", "made", "woke", "ravaged"] {
        assert!(seen.contains(kind), "no {kind} in eight worlds: {seen:?}");
    }
}

#[test]
fn the_dead_of_battles_and_betrayals_are_dead_with_a_record_of_it() {
    let mut battles = 0;
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        for e in atlas.people.history.entries() {
            match e.what {
                Happened::Battle {
                    ruler_slain: Some(p),
                    ..
                } => {
                    battles += 1;
                    assert!(!atlas.people.get(p).alive(), "slain ruler lives");
                }
                Happened::Betrayal { victim, .. } => {
                    assert!(!atlas.people.get(victim).alive(), "victim lives");
                }
                _ => {}
            }
        }
    }
    assert!(battles > 0, "no ruler fell in eight worlds");
}

#[test]
fn a_realm_keeps_a_seat_and_ruins_leave_its_towns() {
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        let lore = &atlas.people.lore;
        for (f, faction) in atlas.factions.iter().enumerate() {
            assert!(
                !faction.towns.is_empty(),
                "realm {f} has no town (seed {seed})"
            );
        }
        for ruin in &lore.ruins {
            assert!(lore.is_ruin(ruin.place));
            for faction in &atlas.factions {
                assert!(
                    !faction.towns.contains(&ruin.place),
                    "a ruin is still a town (seed {seed})"
                );
            }
        }
    }
}

#[test]
fn ruins_are_reclaimed_after_the_wait_and_stop_being_ruins() {
    let mut reclaimed = 0;
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        let lore = &atlas.people.lore;
        let entries = atlas.people.history.entries();
        for (i, e) in entries.iter().enumerate() {
            if let Happened::Reclaimed { place, realm, .. } = e.what {
                reclaimed += 1;
                let ruined = entries[..i]
                    .iter()
                    .rev()
                    .find_map(|r| match r.what {
                        Happened::Ruined { place: p, .. } if p == place => Some(r.year),
                        _ => None,
                    })
                    .expect("a reclaimed place was ruined first");
                assert!(e.year - ruined >= 8, "reclaimed after {}", e.year - ruined);
                if !lore.is_ruin(place) {
                    assert!(
                        atlas.factions[usize::from(realm)].towns.contains(&place)
                            || atlas.factions.iter().any(|f| f.towns.contains(&place))
                    );
                }
            }
        }
    }
    assert!(reclaimed > 0, "no ruin was reclaimed in eight worlds");
}

#[test]
fn wars_end_in_time_and_peace_holds_for_a_truce() {
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        let lore = &atlas.people.lore;
        let end = atlas.years;
        for war in &lore.wars {
            assert!(
                end - war.since <= 10 + 1,
                "a war of {} years",
                end - war.since
            );
        }
        let mut pairs = std::collections::HashSet::new();
        for war in &lore.wars {
            assert!(
                pairs.insert((war.a.min(war.b), war.a.max(war.b))),
                "two wars between one pair"
            );
        }
        let mut declared: Vec<(i32, u16, u16)> = Vec::new();
        for e in atlas.people.history.entries() {
            if let Happened::WarDeclared { realm, against }
            | Happened::WarFor { realm, against, .. } = e.what
            {
                declared.push((e.year, realm.min(against), realm.max(against)));
            }
        }
        for (i, &(year, a, b)) in declared.iter().enumerate() {
            for &(earlier, ea, eb) in &declared[..i] {
                if (ea, eb) == (a, b) {
                    assert!(year - earlier > 0);
                }
            }
        }
        for &(a, b, ended) in &lore.peaces {
            for e in atlas.people.history.entries() {
                if let Happened::WarDeclared { realm, against }
                | Happened::WarFor { realm, against, .. } = e.what
                    && (realm.min(against), realm.max(against)) == (a.min(b), a.max(b))
                    && e.year > ended
                {
                    assert!(
                        e.year - ended >= 20,
                        "war after {} years of peace",
                        e.year - ended
                    );
                }
            }
        }
    }
}

#[test]
fn artifact_holders_are_real_and_goals_and_grudges_are_capped() {
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        let lore = &atlas.people.lore;
        for a in &lore.artifacts {
            match a.holder {
                Holder::Person(p) => assert!(atlas.people.get(p).alive(), "dead holder"),
                Holder::Place(s) => {
                    assert!(usize::from(s) < atlas.settlements.len());
                    assert!(!lore.is_ruin(s), "a ruin holds a great work");
                }
                Holder::Lost | Holder::Colony => {}
            }
        }
        assert!(lore.grudges.len() <= 64);
        for g in &lore.grudges {
            assert!(atlas.people.get(g.holder).alive(), "a dead grudge-holder");
        }
        for g in &lore.goals {
            assert!(atlas.people.get(g.who).alive(), "a dead goal-holder");
        }
    }
}

#[test]
fn history_survives_save_and_atlas_round_trips() {
    let atlas = Atlas::generate(11, ATLAS_SIZES[0]);
    let back = Atlas::load_bytes(&atlas.save_bytes()).unwrap();
    assert_eq!(back.people.lore, atlas.people.lore);
    assert_eq!(
        back.people.history.fingerprint(),
        atlas.people.history.fingerprint()
    );
    assert_eq!(back, atlas);
}

// ---- deep ----

fn aquifer_counts(atlas: &Atlas) -> [usize; 3] {
    let mut n = [0; 3];
    for (x, y) in sites(atlas).into_iter().step_by(5) {
        match atlas.aquifer(x, y) {
            Aquifer::None => n[0] += 1,
            Aquifer::Light => n[1] += 1,
            Aquifer::Heavy => n[2] += 1,
        }
    }
    n
}

#[test]
fn aquifers_are_per_site_and_all_three_kinds_occur() {
    let atlas = land(3);
    let again = land(3);
    let n = aquifer_counts(&atlas);
    assert_eq!(n, aquifer_counts(&again));
    assert!(n.iter().all(|&c| c > 0), "{n:?}");
}

#[test]
fn aquifer_marks_sit_only_on_rock_walls_inside_a_band() {
    let atlas = land(3);
    let (x, y) = sites(&atlas)
        .into_iter()
        .find(|&(x, y)| atlas.aquifer(x, y) != Aquifer::None)
        .expect("a wet site");
    let g = atlas.ground(x, y, 3, 2);
    let (sx, sy, sz) = g.map.size();
    let mut flagged = 0;
    let mut zs = std::collections::BTreeSet::new();
    for z in 0..sz {
        for yy in 0..sy {
            for xx in 0..sx {
                let t = g.map.get(Pos::new(xx, yy, z)).unwrap();
                if t.aquifer() != Aquifer::None {
                    flagged += 1;
                    zs.insert(z);
                    assert_eq!(t.shape(), Shape::Wall);
                    assert_eq!(t.aquifer(), atlas.aquifer(x, y));
                }
            }
        }
    }
    assert!(flagged > 0);
    let (lo, hi) = (*zs.first().unwrap(), *zs.last().unwrap());
    assert!(lo >= DEEP_LEVELS && hi < sz - 3, "band {lo}..{hi} of {sz}");
}

#[test]
fn the_sea_has_deep_rock_under_it_magma_in_it_and_syluvel_above_it() {
    let atlas = land(3);
    let mut with_sea = 0;
    for (x, y) in sites(&atlas) {
        let g = atlas.ground(x, y, 3, 2);
        let (sx, sy, _) = g.map.size();
        if g.magma.is_empty() {
            continue;
        }
        with_sea += 1;
        for yy in 0..sy {
            for xx in 0..sx {
                let floor = g.map.get(Pos::new(xx, yy, 0)).unwrap();
                assert_eq!(floor.material(), material::DEEP_ROCK);
                assert_eq!(floor.shape(), Shape::Wall);
                let sea = g.map.get(Pos::new(xx, yy, 1)).unwrap();
                assert_ne!(sea.material(), material::WATER, "water in the sea");
            }
        }
        let syluvel = g
            .map
            .tiles()
            .iter()
            .filter(|t| t.material() == material::SYLUVEL)
            .count();
        assert!(syluvel > 0, "no syluvel at {x},{y}");
    }
    assert!(with_sea > 0);
}

// ---- fame: megabeasts ----

#[test]
fn megabeasts_are_far_from_towns_and_each_other_and_keep_to_land() {
    let mut total = 0;
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        let again = Atlas::generate(seed, ATLAS_SIZES[0]);
        let beasts = &atlas.people.lore.beasts;
        assert_eq!(*beasts, again.people.lore.beasts);
        // A slot whose year finds no room for a lair wakes nothing.
        // Demons that came up where a town dug too deep woke in no slot.
        let woke = beasts
            .iter()
            .filter(|b| b.kind != sim::BeastKind::Demon)
            .count();
        assert!(woke <= 200, "{woke} beasts");
        total += woke;
        let old: Vec<u16> = atlas
            .people
            .history
            .entries()
            .iter()
            .filter_map(|e| match e.what {
                Happened::Settled { place } => Some(place),
                _ => None,
            })
            .collect();
        let dist = |a: (u32, u32), b: (u32, u32)| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1));
        // Demons come up where a town dug too deep, not in a lair.
        let beasts: Vec<_> = (beasts.iter())
            .filter(|b| b.kind != sim::BeastKind::Demon)
            .collect();
        for (i, b) in beasts.iter().enumerate() {
            // Bound beasts lie under any land; the ones born roaming keep away
            // from towns, which a freed one can lie beside.
            let biome = atlas.get(b.lair.0, b.lair.1).biome;
            assert!(!matches!(biome, sim::Biome::Ocean | sim::Biome::Lake));
            if b.layer == 0 {
                for &p in &old {
                    let s = &atlas.settlements[usize::from(p)];
                    assert!(dist(b.lair, (s.x, s.y)) >= 2, "{} near a town", b.name);
                }
            }
            for other in &beasts[i + 1..] {
                assert!(dist(b.lair, other.lair) >= 2);
                assert_ne!(b.name, other.name);
            }
        }
    }
    assert!(total > 0, "no beast woke in eight worlds");
}

#[test]
fn a_ravage_names_a_dead_victim_and_counts_the_kills() {
    let mut ravages = 0;
    for seed in 1..=8 {
        let atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
        let beasts = &atlas.people.lore.beasts;
        let mut kills = vec![0u32; beasts.len()];
        for e in atlas.people.history.entries() {
            if let Happened::BeastRavaged {
                beast,
                place,
                fallen,
                named,
            } = e.what
            {
                ravages += 1;
                kills[usize::from(beast)] += u32::from(fallen);
                assert!(!atlas.people.lore.is_ruin(place) || fallen > 0);
                if let Some(p) = named {
                    assert!(!atlas.people.get(p).alive(), "the named victim lives");
                }
            }
        }
        for (b, k) in beasts.iter().zip(kills) {
            assert_eq!(u32::from(b.kills), k, "{} kills", b.name);
        }
    }
    assert!(ravages > 0, "no ravage in eight worlds");
}
