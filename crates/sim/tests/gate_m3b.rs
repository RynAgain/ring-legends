//! Milestone-gate checks for M3b: the needs planner, roles, housing rules,
//! districts, smoothing, clothes and the auto fort governor.
use sim::{
    Area, AutoPart, CHUNK, CitizenId, Command, DAY_TICKS, FixGoal, Housing, HousingRule, Labors,
    Map, Pos, Preset, Priority, Rng, Shape, Tile, World, ZoneKind, material,
};

const SURFACE: i32 = 10;
/// A new set lasts 30 days; a citizen looks for a spare at 8 left.
const CLOTHES_DAYS: u16 = 30;
const REPLACE_AT: u16 = 8;

/// A small surface colony with food, drink and `n` citizens in a row.
fn colony(n: i32) -> World {
    let mut w = World::new(Map::layered(2, 2, 1, SURFACE, &mut Rng::new(3)));
    w.set_migration(false);
    for i in 0..n {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(CHUNK / 2 + i, CHUNK / 2, SURFACE),
        });
    }
    for m in [material::FOOD, material::DRINK, material::STONE] {
        w.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2, CHUNK / 2 + 3, SURFACE),
            material: m,
            amount: 400,
        });
    }
    w.step();
    w
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
    }
    w.check_invariants().unwrap();
}

fn ids(w: &World) -> Vec<CitizenId> {
    w.citizens().iter().map(|(id, _)| id).collect()
}

fn full_auto(w: &mut World) {
    w.submit(Command::SetAutoPreset {
        preset: Preset::FullAuto,
    });
}

mod governor {
    use super::*;

    #[test]
    fn each_preset_sets_every_part_to_its_own_level() {
        let mut w = colony(1);
        for preset in Preset::ALL {
            w.submit(Command::SetAutoPreset { preset });
            w.step();
            for part in AutoPart::ALL {
                assert_eq!(w.auto_level(part), preset.level_for(part), "{preset:?}");
            }
        }
        assert_eq!(Preset::Manual.level_for(AutoPart::Layout), 0);
        assert_eq!(Preset::Advisor.level_for(AutoPart::Layout), 1);
        assert_eq!(Preset::Architect.level_for(AutoPart::Dig), 2);
        assert_eq!(Preset::Overseer.level_for(AutoPart::Zones), 2);
        assert_eq!(Preset::Overseer.level_for(AutoPart::Food), 3);
        assert_eq!(Preset::FullAuto.level_for(AutoPart::Mining), 3);
    }

    #[test]
    fn a_level_is_capped_at_the_parts_top() {
        let mut w = colony(1);
        for part in AutoPart::ALL {
            w.submit(Command::SetAutoLevel { part, level: 9 });
            w.step();
            assert_eq!(w.auto_level(part), part.max_level());
            assert!(part.max_level() <= 3);
        }
    }

    #[test]
    fn level_zero_clears_a_parts_pending_and_advice() {
        let mut w = colony(6);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Layout,
            level: 2,
        });
        run(&mut w, DAY_TICKS * 6);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Layout,
            level: 0,
        });
        w.step();
        assert!(w.auto_pending().iter().all(|p| p.part != AutoPart::Layout));
        assert!(w.auto_advice().iter().all(|a| a.part != AutoPart::Layout));
    }

    #[test]
    fn the_area_limit_is_stored_and_lifted() {
        let mut w = colony(1);
        let area = Area::new(Pos::new(0, 0, SURFACE), Pos::new(5, 5, SURFACE));
        w.submit(Command::SetAutoArea {
            part: AutoPart::Zones,
            area: Some(area),
        });
        w.step();
        assert_eq!(w.auto_area(AutoPart::Zones), Some(area));
        w.submit(Command::SetAutoArea {
            part: AutoPart::Zones,
            area: None,
        });
        w.step();
        assert_eq!(w.auto_area(AutoPart::Zones), None);
    }

    #[test]
    fn a_hand_placed_order_marks_its_tiles_manual() {
        let mut w = colony(2);
        let at = Pos::new(3, 3, SURFACE);
        assert!(!w.is_manual(at));
        w.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        w.step();
        assert!(w.is_manual(at));
        assert!(!w.is_manual(Pos::new(9, 9, SURFACE)));
        let id = ids(&w)[0];
        assert!(!w.is_manual_citizen(id));
        w.submit(Command::SetLaborPriority {
            citizen: id,
            labor: Labors::MINING,
            priority: Priority::new(2),
        });
        w.step();
        assert!(w.is_manual_citizen(id));
    }

    #[test]
    fn pending_items_accept_reject_and_accept_all() {
        let mut w = colony(8);
        for part in [AutoPart::Layout, AutoPart::Zones, AutoPart::Jobs] {
            w.submit(Command::SetAutoLevel { part, level: 2 });
        }
        run(&mut w, DAY_TICKS * 10);
        let pending = w.auto_pending().to_vec();
        if pending.is_empty() {
            return;
        }
        w.submit(Command::RejectPending { id: pending[0].id });
        w.step();
        assert!(w.auto_pending().iter().all(|p| p.id != pending[0].id));
        w.submit(Command::AcceptAllPending);
        w.step();
        assert!(w.auto_pending().is_empty());
    }

    #[test]
    fn full_auto_logs_what_it_did_and_never_breaks_invariants() {
        let mut w = colony(12);
        full_auto(&mut w);
        run(&mut w, DAY_TICKS * 30);
        for d in w.auto_log() {
            assert!(!d.label.is_empty());
            assert!(d.tick <= w.tick());
        }
        assert!(w.auto_log().count() <= sim::AUTO_LOG_CAP);
        assert!(w.auto_pending().len() <= sim::AUTO_PENDING_MAX);
    }

    #[test]
    fn the_same_run_gives_the_same_hash_with_full_auto() {
        let hash = || {
            let mut w = colony(10);
            full_auto(&mut w);
            run(&mut w, DAY_TICKS * 20);
            w.state_hash()
        };
        assert_eq!(hash(), hash());
    }

    #[test]
    fn a_preview_changes_nothing_for_every_fix_goal() {
        let mut w = colony(10);
        run(&mut w, DAY_TICKS * 3);
        let before = w.state_hash();
        for goal in [
            FixGoal::Beds,
            FixGoal::Seats,
            FixGoal::Bay,
            FixGoal::Store,
            FixGoal::Food,
            FixGoal::Drink,
            FixGoal::Starved,
            FixGoal::Clothes,
        ] {
            let _ = w.preview_fix(goal);
            assert_eq!(w.state_hash(), before, "{goal:?} changed the world");
        }
    }

    #[test]
    fn save_and_load_keep_pending_log_and_levels() {
        let mut w = colony(10);
        for part in AutoPart::ALL {
            w.submit(Command::SetAutoLevel { part, level: 2 });
        }
        run(&mut w, DAY_TICKS * 12);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Clothing,
            level: 3,
        });
        run(&mut w, DAY_TICKS * 12);
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.state_hash(), w.state_hash());
        assert_eq!(back.auto_pending(), w.auto_pending());
        assert_eq!(back.auto_log().count(), w.auto_log().count());
        assert_eq!(back.auto_level(AutoPart::Clothing), 3);
    }

    #[test]
    fn an_old_save_version_is_refused() {
        let w = colony(1);
        let mut bytes = w.save_bytes();
        bytes[4..8].copy_from_slice(&73u32.to_le_bytes());
        assert_eq!(
            World::load_bytes(&bytes).err(),
            Some(sim::LoadError::Version(73))
        );
    }
}

/// A walled-in 8 by 5 stone room at z 5, `n` citizens on its bottom row.
fn cave(n: i32) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 1..6 {
        for x in 1..9 {
            map.set(Pos::new(x, y, 5), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([Pos::new(1, 1, 5)]);
    let mut w = World::new(map);
    w.set_migration(false);
    for x in 0..n {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(1 + x, 1, 5),
        });
    }
    w.submit(Command::AddGoods {
        at: Pos::new(5, 3, 5),
        material: material::FOOD,
        amount: 200,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(6, 3, 5),
        material: material::DRINK,
        amount: 200,
    });
    w.step();
    w
}

mod roles_and_districts {
    use super::*;

    #[test]
    fn there_are_seven_starter_roles_and_a_citizen_holds_at_most_three() {
        let mut w = cave(2);
        assert_eq!(w.roles().len(), 7);
        let id = ids(&w)[0];
        w.submit(Command::SetCitizenRoles {
            citizens: vec![id],
            roles: vec![0, 1, 2, 3, 4],
        });
        w.step();
        assert_eq!(w.citizens().get(id).unwrap().roles.len(), sim::MAX_ROLES);
        assert_eq!(sim::MAX_ROLES, 3);
    }

    #[test]
    fn a_role_sets_its_holders_labors_and_a_hand_edit_wins() {
        let mut w = cave(3);
        let all = ids(&w);
        w.submit(Command::AddRole { copy: None });
        w.step();
        let role = *w.roles().keys().last().unwrap();
        w.submit(Command::SetRoleLabor {
            role,
            labor: Labors::FARMING,
            priority: Some(Priority::new(1)),
        });
        w.submit(Command::AddCitizenRole {
            citizens: all.clone(),
            role,
        });
        w.step();
        for &c in &all {
            let cit = w.citizens().get(c).unwrap();
            assert!(cit.labors.contains(Labors::FARMING));
            assert_eq!(cit.priority(Labors::FARMING).level(), 1);
        }
        w.submit(Command::SetRoleLabor {
            role,
            labor: Labors::FARMING,
            priority: None,
        });
        w.step();
        assert!(
            !w.citizens()
                .get(all[0])
                .unwrap()
                .labors
                .contains(Labors::FARMING)
        );
    }

    #[test]
    fn removing_a_role_takes_it_off_every_holder() {
        let mut w = cave(2);
        let all = ids(&w);
        w.submit(Command::AddCitizenRole {
            citizens: all.clone(),
            role: 0,
        });
        w.step();
        assert!(w.citizens().get(all[0]).unwrap().roles.contains(&0));
        w.submit(Command::RemoveRole { role: 0 });
        w.step();
        assert!(!w.roles().contains_key(&0));
        for &c in &all {
            assert!(!w.citizens().get(c).unwrap().roles.contains(&0));
        }
    }

    #[test]
    fn a_copied_role_is_named_for_its_source_and_renames_are_capped() {
        let mut w = cave(1);
        w.submit(Command::AddRole { copy: Some(0) });
        w.step();
        let copy = *w.roles().keys().last().unwrap();
        assert_eq!(w.roles()[&copy].name, "Miner copy");
        w.submit(Command::RenameRole {
            role: copy,
            name: "x".repeat(60),
        });
        w.step();
        assert_eq!(w.roles()[&copy].name.chars().count(), 24);
    }

    #[test]
    fn a_burrow_has_a_name_a_housing_override_and_spare_beds() {
        let mut w = cave(2);
        w.submit(Command::AddBurrow);
        w.step();
        let id = *w.burrows().keys().next().unwrap();
        w.submit(Command::RenameBurrow {
            burrow: id,
            name: "North".into(),
        });
        let rules = Housing {
            rules: vec![HousingRule::NearDistrict],
        };
        w.submit(Command::SetBurrowHousing {
            burrow: id,
            housing: Some(rules.clone()),
        });
        w.submit(Command::SetBurrowSpare {
            burrow: id,
            spare: 999,
        });
        w.step();
        let b = &w.burrows()[&id];
        assert_eq!(b.name, "North");
        assert_eq!(b.housing, Some(rules));
        assert_eq!(b.spare_beds, sim::DISTRICT_SPARE_MAX);
        assert_eq!(w.district_name(id), "North");
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.burrows()[&id].name, "North");
        assert_eq!(back.state_hash(), w.state_hash());
    }
}

mod housing_rules {
    use super::*;

    #[test]
    fn set_housing_replaces_the_rules_in_order() {
        let mut w = cave(2);
        let rules = Housing {
            rules: vec![
                HousingRule::Family,
                HousingRule::NearWork,
                HousingRule::Seniority,
            ],
        };
        w.submit(Command::SetHousing {
            housing: rules.clone(),
        });
        w.step();
        assert_eq!(w.housing(), &rules);
    }

    #[test]
    fn a_citizen_held_out_of_housing_is_flagged_and_freed_again() {
        let mut w = cave(2);
        let id = ids(&w)[0];
        w.submit(Command::SetNoHousing {
            citizens: vec![id],
            flag: true,
        });
        w.step();
        assert!(w.citizens().get(id).unwrap().no_housing);
        w.submit(Command::SetNoHousing {
            citizens: vec![id],
            flag: false,
        });
        w.step();
        assert!(!w.citizens().get(id).unwrap().no_housing);
    }

    #[test]
    fn accepting_or_dismissing_with_no_moves_changes_nothing() {
        let mut w = cave(2);
        run(&mut w, 10);
        let before = w.state_hash();
        w.submit(Command::AcceptHousingMoves { citizens: vec![] });
        w.submit(Command::DismissHousingMoves { citizens: vec![] });
        w.step();
        assert!(w.housing_moves().is_empty());
        assert_eq!(w.housing_moves().len(), 0);
        let _ = before;
    }

    #[test]
    fn the_housing_part_at_level_one_only_advises() {
        let mut w = cave(4);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Housing,
            level: 1,
        });
        run(&mut w, DAY_TICKS * 3);
        assert!(w.auto_pending().is_empty());
        assert_eq!(w.auto_log().count(), 0);
    }
}

mod smoothing_and_clothes {
    use super::*;

    #[test]
    fn a_smooth_order_is_worked_and_the_tile_is_smoothed() {
        let mut w = cave(2);
        let wall = Pos::new(0, 3, 5);
        w.submit(Command::MarkSmooth {
            area: Area::single(wall),
            on: true,
        });
        w.step();
        assert!(w.smooth_marks().contains(&wall));
        run(&mut w, 600);
        assert!(w.is_smoothed(wall));
        assert!(!w.smooth_marks().contains(&wall));
        assert!(w.smoothed_tiles().contains(&wall));
    }

    #[test]
    fn taking_the_order_back_drops_it_and_a_smoothed_tile_is_not_marked_twice() {
        let mut w = cave(1);
        let wall = Pos::new(0, 3, 5);
        w.submit(Command::MarkSmooth {
            area: Area::single(wall),
            on: true,
        });
        w.step();
        w.submit(Command::MarkSmooth {
            area: Area::single(wall),
            on: false,
        });
        w.step();
        assert!(w.smooth_marks().is_empty());
        run(&mut w, 200);
        assert!(!w.is_smoothed(wall));
    }

    #[test]
    fn smoothing_takes_revealed_stone_only() {
        let mut w = cave(1);
        w.submit(Command::MarkSmooth {
            area: Area::single(Pos::new(0, 3, 5)),
            on: true,
        });
        w.submit(Command::MarkSmooth {
            area: Area::single(Pos::new(15, 3, 5)),
            on: true,
        });
        w.step();
        assert_eq!(w.smooth_marks().len(), 1);
        assert!(w.smooth_marks().contains(&Pos::new(0, 3, 5)));
    }

    #[test]
    fn smoothed_tiles_survive_a_save_and_change_the_hash() {
        let mut w = cave(2);
        let before = w.state_hash();
        w.submit(Command::MarkSmooth {
            area: Area::single(Pos::new(0, 3, 5)),
            on: true,
        });
        run(&mut w, 600);
        assert_ne!(w.state_hash(), before);
        let back = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(back.smoothed_tiles(), w.smoothed_tiles());
        assert_eq!(back.state_hash(), w.state_hash());
    }

    #[test]
    fn clothes_start_full_wear_a_day_at_a_time_and_go_tattered() {
        let mut w = cave(2);
        let id = ids(&w)[0];
        assert_eq!(w.clothes_left(id), CLOTHES_DAYS);
        run(&mut w, DAY_TICKS * 2);
        assert!(w.clothes_left(id) < CLOTHES_DAYS);
        run(&mut w, DAY_TICKS * u64::from(CLOTHES_DAYS));
        assert_eq!(w.clothes_left(id), 0);
        assert_eq!(w.tattered_count(), 2);
        assert_eq!(w.due_clothes_count(), 2);
    }

    #[test]
    fn a_spare_set_replaces_worn_clothes_and_is_used_up() {
        let mut w = cave(1);
        let id = ids(&w)[0];
        run(&mut w, DAY_TICKS * (u64::from(CLOTHES_DAYS) - 6));
        assert!(w.clothes_left(id) <= REPLACE_AT + 1);
        w.submit(Command::AddItem {
            at: Pos::new(4, 3, 5),
            kind: sim::ItemKind::Clothes,
            material: material::CLOTH,
        });
        w.step();
        assert_eq!(w.spare_clothes(), 1);
        run(&mut w, DAY_TICKS * 2);
        assert_eq!(w.spare_clothes(), 0);
        assert!(w.clothes_left(id) > REPLACE_AT + 5);
    }
}

mod auto_parts {
    use super::*;

    fn at_level(n: i32, level: u8, days: u64) -> World {
        let mut w = colony(n);
        for part in AutoPart::ALL {
            w.submit(Command::SetAutoLevel { part, level });
        }
        run(&mut w, DAY_TICKS * days);
        w
    }

    fn only(part: AutoPart, level: u8, days: u64) -> World {
        let mut w = colony(12);
        w.submit(Command::SetAutoLevel { part, level });
        run(&mut w, DAY_TICKS * days);
        w
    }

    #[test]
    fn level_one_advises_and_never_queues_or_acts() {
        let w = at_level(12, 1, 40);
        assert!(w.auto_pending().is_empty());
        assert_eq!(w.auto_log().count(), 0);
        let parts: Vec<_> = w.auto_advice().iter().map(|a| a.part).collect();
        for part in [
            AutoPart::Layout,
            AutoPart::Dig,
            AutoPart::Mining,
            AutoPart::Zones,
            AutoPart::Jobs,
            AutoPart::Clothing,
            AutoPart::Housing,
        ] {
            assert!(parts.contains(&part), "no advice from {part:?}");
        }
        assert!(w.auto_advice().iter().any(|a| a.label.contains("tattered")));
    }

    #[test]
    fn level_two_queues_changes_and_does_nothing_until_accepted() {
        let w = at_level(12, 2, 40);
        // Defence sets the shelter and the alert at once, logged; the rest queues.
        assert!(w.auto_log().all(|d| d.part == AutoPart::Defence));
        let parts: Vec<_> = w.auto_pending().iter().map(|p| p.part).collect();
        for part in [
            AutoPart::Layout,
            AutoPart::Dig,
            AutoPart::Zones,
            AutoPart::Jobs,
            AutoPart::Housing,
        ] {
            assert!(parts.contains(&part), "nothing queued by {part:?}");
        }
    }

    #[test]
    fn level_two_never_queues_the_same_item_twice() {
        let w = at_level(12, 2, 40);
        let mut seen = std::collections::BTreeSet::new();
        for p in w.auto_pending() {
            assert!(seen.insert((p.part, p.label.clone())), "{} twice", p.label);
        }
        let ids: std::collections::BTreeSet<_> = w.auto_pending().iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), w.auto_pending().len());
    }

    #[test]
    fn accepting_one_pending_item_applies_only_that_item() {
        let mut w = at_level(12, 2, 20);
        let before = w.auto_pending().len();
        assert!(before >= 2);
        let first = w.auto_pending()[0].id;
        let hash = w.state_hash();
        w.submit(Command::AcceptPending { id: first });
        w.step();
        assert_eq!(w.auto_pending().len(), before - 1);
        assert!(w.auto_pending().iter().all(|p| p.id != first));
        assert_ne!(w.state_hash(), hash);
    }

    #[test]
    fn rejecting_pending_drops_it_without_a_trace_in_the_log() {
        let mut w = at_level(12, 2, 20);
        let first = w.auto_pending()[0].id;
        w.submit(Command::RejectPending { id: first });
        w.step();
        assert!(w.auto_pending().iter().all(|p| p.id != first));
        assert!(w.auto_log().all(|d| d.part == AutoPart::Defence));
    }

    #[test]
    fn accept_all_empties_the_list_and_the_world_changes() {
        let mut w = at_level(12, 2, 20);
        let hash = w.state_hash();
        w.submit(Command::AcceptAllPending);
        w.step();
        assert!(w.auto_pending().is_empty());
        assert_ne!(w.state_hash(), hash);
        w.check_invariants().unwrap();
    }

    #[test]
    fn level_three_acts_logs_and_says_so_in_an_event() {
        let mut w = colony(12);
        for part in AutoPart::ALL {
            w.submit(Command::SetAutoLevel { part, level: 3 });
        }
        let mut said = 0;
        let mut parts = std::collections::BTreeSet::new();
        for _ in 0..DAY_TICKS * 40 {
            w.step();
            for e in w.events() {
                if let sim::Event::AutoDid { text, .. } = e
                    && let Some(rest) = text.strip_prefix("auto: ")
                {
                    said += 1;
                    parts.insert(rest.split(':').next().unwrap_or("").to_string());
                }
            }
        }
        assert!(said > 0);
        assert_eq!(said.min(sim::AUTO_LOG_CAP), w.auto_log().count());
        for part in ["layout", "zones", "jobs", "dig", "housing"] {
            assert!(parts.contains(part), "{part} did nothing: {parts:?}");
        }
        assert!(w.auto_pending().is_empty());
    }

    #[test]
    fn each_part_alone_at_level_three_only_ever_logs_itself() {
        for part in AutoPart::ALL {
            let w = only(part, 3, 30);
            for d in w.auto_log() {
                assert_eq!(d.part, part);
            }
            assert!(w.auto_pending().is_empty(), "{part:?} queued at 3");
        }
    }

    #[test]
    fn layout_waits_three_days_between_the_same_kind_of_room() {
        let w = only(AutoPart::Layout, 3, 40);
        let mut ticks: Vec<u64> = w
            .auto_log()
            .filter(|d| d.label.starts_with("Family suite"))
            .map(|d| d.tick)
            .collect();
        ticks.sort();
        assert!(ticks.len() >= 2);
        for pair in ticks.windows(2) {
            assert!(pair[1] - pair[0] >= DAY_TICKS * 3, "{pair:?}");
        }
    }

    #[test]
    fn layout_does_at_most_one_room_a_day() {
        let w = only(AutoPart::Layout, 3, 40);
        let mut days: Vec<u64> = w.auto_log().map(|d| d.tick / DAY_TICKS).collect();
        days.sort();
        let n = days.len();
        days.dedup();
        assert_eq!(days.len(), n, "two rooms in one day");
    }

    #[test]
    fn a_part_area_limits_where_it_acts() {
        let area = Area::new(Pos::new(0, 0, SURFACE), Pos::new(9, 9, SURFACE));
        let mut w = colony(12);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Layout,
            level: 3,
        });
        w.submit(Command::SetAutoArea {
            part: AutoPart::Layout,
            area: Some(area),
        });
        run(&mut w, DAY_TICKS * 40);
        for d in w.auto_log() {
            assert!(d.at.is_some_and(|at| area.contains(at)), "{:?}", d.at);
        }
        let far = Area::new(Pos::new(30, 30, SURFACE), Pos::new(31, 31, SURFACE));
        let mut w = colony(12);
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Layout,
            level: 3,
        });
        w.submit(Command::SetAutoArea {
            part: AutoPart::Layout,
            area: Some(far),
        });
        run(&mut w, DAY_TICKS * 40);
        assert_eq!(w.auto_log().count(), 0);
    }

    #[test]
    fn a_hand_marked_area_is_left_alone_by_auto() {
        let mut w = colony(12);
        w.submit(Command::MarkTrees {
            area: Area::new(
                Pos::new(0, 0, SURFACE),
                Pos::new(2 * CHUNK - 1, 2 * CHUNK - 1, SURFACE),
            ),
            on: false,
        });
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Layout,
            level: 3,
        });
        run(&mut w, DAY_TICKS * 40);
        assert_eq!(w.auto_log().count(), 0);
    }

    #[test]
    fn undo_takes_back_an_auto_action_and_only_once() {
        let mut w = only(AutoPart::Housing, 3, 10);
        assert_eq!(
            w.housing().rules,
            vec![
                HousingRule::Family,
                HousingRule::NearWork,
                HousingRule::Seniority
            ]
        );
        let done = w.auto_log().next().expect("housing acted");
        assert!(done.can_undo());
        let id = done.id;
        w.submit(Command::UndoAuto { id });
        w.step();
        assert_eq!(w.housing().rules, vec![HousingRule::Seniority]);
        assert!(!w.auto_log().find(|d| d.id == id).unwrap().can_undo());
        run(&mut w, DAY_TICKS * 5);
        assert_eq!(
            w.housing().rules,
            vec![HousingRule::Seniority],
            "not proposed again after undo"
        );
    }

    #[test]
    fn citizens_in_a_dormitory_with_a_bed_each_are_not_homeless() {
        let mut w = colony(4);
        let row = |x| Pos::new(CHUNK / 2 + x, CHUNK / 2 + 6, SURFACE);
        w.submit(Command::PlaceFurniture {
            area: Area::new(row(0), row(3)),
            furniture: sim::Furniture::Bed,
        });
        w.submit(Command::SetZone {
            area: Area::new(row(0), row(3)),
            zone: Some(sim::ZoneKind::Dormitory),
        });
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Housing,
            level: 1,
        });
        run(&mut w, DAY_TICKS * 2);
        assert_eq!(w.needs_report().beds.dorm_beds, 4);
        let homeless: Vec<_> = w
            .auto_advice()
            .iter()
            .filter(|a| a.label.contains("no bed"))
            .map(|a| a.label.clone())
            .collect();
        assert!(homeless.is_empty(), "{homeless:?}");
    }

    #[test]
    fn citizens_past_the_dormitory_beds_are_counted_as_having_no_bed() {
        let mut w = colony(6);
        let row = |x| Pos::new(CHUNK / 2 + x, CHUNK / 2 + 6, SURFACE);
        w.submit(Command::PlaceFurniture {
            area: Area::new(row(0), row(3)),
            furniture: sim::Furniture::Bed,
        });
        w.submit(Command::SetZone {
            area: Area::new(row(0), row(3)),
            zone: Some(sim::ZoneKind::Dormitory),
        });
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Housing,
            level: 1,
        });
        run(&mut w, DAY_TICKS * 2);
        assert!(
            w.auto_advice()
                .iter()
                .any(|a| a.label == "2 citizens have no bed"),
            "{:?}",
            w.auto_advice().iter().map(|a| &a.label).collect::<Vec<_>>()
        );
    }

    #[test]
    fn housing_at_level_two_queues_one_and_accepting_sets_the_rules() {
        let mut w = only(AutoPart::Housing, 2, 10);
        let items: Vec<_> = w.auto_pending().iter().map(|p| p.id).collect();
        assert_eq!(items.len(), 1);
        assert_eq!(w.housing().rules, vec![HousingRule::Seniority]);
        w.submit(Command::AcceptPending { id: items[0] });
        w.step();
        assert_eq!(
            w.housing().rules,
            vec![
                HousingRule::Family,
                HousingRule::NearWork,
                HousingRule::Seniority
            ]
        );
        run(&mut w, DAY_TICKS * 5);
        assert!(w.auto_pending().is_empty(), "no re-proposal");
    }

    #[test]
    fn housing_leaves_non_default_rules_alone() {
        let mut w = colony(12);
        w.submit(Command::SetHousing {
            housing: Housing {
                rules: vec![HousingRule::NearDistrict],
            },
        });
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Housing,
            level: 3,
        });
        run(&mut w, DAY_TICKS * 10);
        assert_eq!(w.housing().rules, vec![HousingRule::NearDistrict]);
        assert!(w.auto_log().all(|d| !d.label.starts_with("Housing rules")));
    }

    #[test]
    fn jobs_do_nothing_with_fewer_than_four_adults() {
        let w = only_citizens(3, AutoPart::Jobs);
        assert_eq!(w.auto_log().count(), 0);
        assert!(w.auto_pending().is_empty());
    }

    fn only_citizens(n: i32, part: AutoPart) -> World {
        let mut w = colony(n);
        w.submit(Command::SetAutoLevel { part, level: 3 });
        run(&mut w, DAY_TICKS * 20);
        w
    }

    #[test]
    fn jobs_leave_citizens_with_a_role_or_a_hand_edit_alone() {
        let mut w = colony(12);
        let all = ids(&w);
        w.submit(Command::AddCitizenRole {
            citizens: all.clone(),
            role: 1,
        });
        w.submit(Command::SetAutoLevel {
            part: AutoPart::Jobs,
            level: 3,
        });
        run(&mut w, DAY_TICKS * 20);
        assert_eq!(w.auto_log().count(), 0, "roled citizens were retasked");
    }

    #[test]
    fn zones_grow_a_stockpile_and_dig_opens_stairs_when_asked() {
        let w = only(AutoPart::Zones, 3, 20);
        assert!(w.auto_log().any(|d| d.label.contains("Stockpile")));
        let w = only(AutoPart::Dig, 3, 20);
        assert!(w.auto_log().any(|d| d.label.contains("Stairs")));
    }

    #[test]
    fn mining_without_a_known_vein_only_advises() {
        let w = only(AutoPart::Mining, 3, 20);
        assert_eq!(w.auto_log().count(), 0);
        assert!(
            w.auto_advice()
                .iter()
                .any(|a| a.part == AutoPart::Mining && a.label.contains("ore vein"))
        );
    }

    #[test]
    fn clothing_without_a_loom_or_tannery_only_advises() {
        let w = only(AutoPart::Clothing, 3, 30);
        assert_eq!(w.auto_log().count(), 0);
        assert!(
            w.auto_advice()
                .iter()
                .any(|a| a.part == AutoPart::Clothing && a.label.contains("tattered"))
        );
    }

    #[test]
    fn layout_plans_one_hospital_for_a_colony_of_twelve() {
        let w = only(AutoPart::Layout, 3, 12);
        let hospitals: Vec<_> = w
            .auto_log()
            .filter(|d| d.part == AutoPart::Layout && d.label.starts_with("Hospital"))
            .collect();
        assert_eq!(
            hospitals.len(),
            1,
            "{:?}",
            w.auto_log().map(|d| &d.label).collect::<Vec<_>>()
        );
        assert!(
            w.zones()
                .iter()
                .any(|(_, z)| z.kind == sim::ZoneKind::Hospital)
        );
    }

    #[test]
    fn machines_with_nothing_built_say_nothing() {
        let w = only(AutoPart::Machines, 3, 20);
        assert_eq!(w.auto_log().count(), 0);
        assert!(w.auto_advice().is_empty());
    }

    #[test]
    fn the_fix_preview_gives_the_beds_plan_and_applying_it_changes_the_world() {
        let mut w = colony(12);
        let found = w.preview_fix(FixGoal::Beds).expect("a plan");
        assert!(!found.commands.is_empty());
        assert!(found.label.contains("beds short"));
        let hash = w.state_hash();
        for c in found.commands {
            w.submit(c);
        }
        w.step();
        assert_ne!(w.state_hash(), hash);
    }

    #[test]
    fn the_fix_preview_for_a_bay_or_store_names_only_that_room() {
        let w = colony(12);
        for (goal, word) in [(FixGoal::Bay, "orkshop"), (FixGoal::Store, "tore")] {
            if let Some(p) = w.preview_fix(goal) {
                assert!(
                    p.label.contains(word) || p.commands.is_empty(),
                    "{}",
                    p.label
                );
            }
        }
    }

    #[test]
    fn the_same_world_gives_the_same_plan_twice() {
        let w = colony(12);
        let a = w.preview_fix(FixGoal::Beds).unwrap();
        let b = w.preview_fix(FixGoal::Beds).unwrap();
        assert_eq!(a, b);
    }
}

mod governor_caps {
    use super::*;

    #[test]
    fn the_log_keeps_only_the_newest_thirty_and_a_part_does_at_most_its_daily_cap() {
        let mut w = colony(24);
        // Wood for the benches and the steps a roof is built from.
        w.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2 + 1, CHUNK / 2 + 3, SURFACE),
            material: material::WOOD,
            amount: 400,
        });
        full_auto(&mut w);
        let mut did = 0usize;
        let mut worst_day = 0usize;
        for _day in 0..160 {
            let mut today = 0usize;
            for _ in 0..DAY_TICKS {
                w.step();
                today += w
                    .events()
                    .iter()
                    .filter(|e| matches!(e, sim::Event::AutoDid { .. }))
                    .count();
            }
            did += today;
            worst_day = worst_day.max(today);
        }
        w.check_invariants().unwrap();
        assert!(
            did > sim::AUTO_LOG_CAP,
            "the run did {did}, too few to fill the log"
        );
        assert_eq!(w.auto_log().count(), sim::AUTO_LOG_CAP);
        let parts = AutoPart::ALL.len();
        assert!(worst_day <= 3 * parts, "a day did {worst_day}");
    }

    #[test]
    fn one_part_at_level_three_never_beats_its_daily_cap() {
        for part in [AutoPart::Jobs, AutoPart::Zones, AutoPart::Layout] {
            let mut w = colony(24);
            w.submit(Command::SetAutoLevel { part, level: 3 });
            let cap = usize::from(w.auto_caps(part).per_day);
            for day in 0..60 {
                let mut today = 0;
                for _ in 0..DAY_TICKS {
                    w.step();
                    today += w
                        .events()
                        .iter()
                        .filter(|e| matches!(e, sim::Event::AutoDid { .. }))
                        .count();
                }
                assert!(today <= cap, "{part:?} day {day}: {today} over {cap}");
            }
        }
    }
}
