//! The Colony and World hub pages read back the words and actions the
//! panels always had, with the new widgets' cells added.

use crate::tests::test_view;
use crate::ui::{Block, Tone};
use crate::*;

fn cells(rows: &[PanelRow]) -> Vec<&PanelLine> {
    rows.iter().flatten().collect()
}

fn has(rows: &[PanelRow], action: Action, label: &str) -> bool {
    cells(rows)
        .iter()
        .any(|(a, l)| *a == Some(action) && l == label)
}

#[test]
fn the_storyteller_form_keeps_its_rows_and_picks_a_difficulty_from_a_radio() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    let rows = storyteller_rows(&sim.world);
    assert_eq!(rows[0][0].1, "Storyteller");
    assert!(has(&rows, Action::CycleDifficulty, "Difficulty: Standard"));
    assert!(has(&rows, Action::TogglePauseThreats, "Pause threats: off"));
    for d in [
        sim::Difficulty::Gentle,
        sim::Difficulty::Standard,
        sim::Difficulty::Harsh,
    ] {
        assert!(has(&rows, Action::SetDifficulty(d), d.name()), "{d:?}");
    }
    dispatch(
        &mut view,
        &mut sim,
        Action::SetDifficulty(sim::Difficulty::Harsh),
    );
    sim.world.apply_pending();
    assert_eq!(sim.world.difficulty(), sim::Difficulty::Harsh);
    let rows = storyteller_rows(&sim.world);
    assert!(has(&rows, Action::CycleDifficulty, "Difficulty: Harsh"));
}

#[test]
fn the_auto_fort_table_keeps_the_area_buttons_under_one_heading() {
    let sim = new_sim(1, AREA);
    let rows = auto_fort_rows(&sim.world);
    assert_eq!(rows[0][0].1, "Auto fort (')");
    assert_eq!(rows[1].len(), sim::Preset::ALL.len());
    for part in sim::AutoPart::ALL {
        let row = rows
            .iter()
            .find(|r| r[0].1.starts_with(&format!("{} (max", part.name())))
            .unwrap_or_else(|| panic!("no row for {part:?}"));
        for l in 0..=part.max_level() {
            assert_eq!(row[1 + usize::from(l)].0, Some(Action::AutoLevel(part, l)));
        }
        assert_eq!(row[5], (Some(Action::AutoSetArea(part)), "Set area".into()));
    }
}

#[test]
fn the_auto_fort_page_shows_the_phase_and_a_favour_button_for_each_room() {
    let sim = new_sim(1, AREA);
    let rows = auto_fort_rows(&sim.world);
    assert!(rows.iter().any(|r| r[0].1.starts_with("Phase: Found")));
    for room in sim::RoomFor::ALL {
        let row = rows
            .iter()
            .find(|r| r[0].1 == format!("{} favour", room.name()))
            .unwrap_or_else(|| panic!("no favour row for {room:?}"));
        for (cell, favour) in row[1..].iter().zip(sim::Favour::ALL) {
            assert_eq!(cell.0, Some(Action::AutoFavour(room, favour)));
        }
    }
}

#[test]
fn the_posts_table_marks_the_picked_post_and_keeps_every_button() {
    let sim = new_sim(1, AREA);
    let rows = post_rows(&sim.world, Some(Post::Sheriff));
    assert_eq!(rows[0][0].1, "Posts (4)");
    let picked = cells(&rows)
        .into_iter()
        .find(|(a, _)| *a == Some(Action::PickPost(Post::Sheriff)))
        .unwrap();
    assert!(picked.1.starts_with("> Sheriff"), "{}", picked.1);
    assert!(rows.iter().any(|r| r[0].1 == "Appoint Sheriff"));
}

#[test]
fn the_justice_and_trade_pages_have_their_titles_and_empty_states() {
    let sim = new_sim(1, AREA);
    let justice = justice_rows(&sim.world, None);
    assert_eq!(justice[0][0].1, "Justice (6)");
    let trade = trade_rows(&sim.world);
    assert_eq!(trade[0][0].1, "Trade (5)");
    assert_eq!(trade[1][0].1, "No caravan at the depot");
}

#[test]
fn the_news_filters_live_in_a_drawer_under_the_log() {
    let sim = new_sim(1, AREA);
    let closed = news_page(&sim.watch, false).flatten();
    assert_eq!(closed[0][0].1, "News (F10)");
    assert_eq!(
        closed[1][0],
        (Some(Action::ToggleNewsFilters), "Filters".to_string())
    );
    assert_eq!(closed[2][0].1, "No news");
    assert_eq!(closed.len(), 3);
    let open = news_page(&sim.watch, true).flatten();
    for kind in alerts::Kind::ALL {
        let row = open
            .iter()
            .find(|r| r[0].1.starts_with(kind.label()))
            .unwrap_or_else(|| panic!("no row for {kind:?}"));
        assert_eq!(row[0].0, Some(Action::AlertShown(kind)));
        assert_eq!(row.len(), if kind.can_pause() { 2 } else { 1 });
    }
}

#[test]
fn the_settings_steppers_step_both_ways_and_the_debug_toggle_flips() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    let rows = settings_rows(&view.feel, view.debug);
    assert_eq!(rows[0][0].1, "Settings (F11)");
    for (row, down, up) in [
        (1, Action::PrevZoomStep, Action::NextZoomStep),
        (2, Action::PrevTrackpad, Action::NextTrackpad),
        (3, Action::PrevUiScale, Action::NextUiScale),
    ] {
        assert_eq!(rows[row][1], (Some(down), "-".to_string()));
        assert_eq!(rows[row][2], (Some(up), "+".to_string()));
    }
    let start = view.feel;
    for (down, up) in [
        (Action::PrevZoomStep, Action::NextZoomStep),
        (Action::PrevTrackpad, Action::NextTrackpad),
        (Action::PrevUiScale, Action::NextUiScale),
    ] {
        dispatch(&mut view, &mut sim, up);
        assert_ne!(view.feel, start);
        dispatch(&mut view, &mut sim, down);
        assert_eq!(view.feel, start);
        dispatch(&mut view, &mut sim, down);
        dispatch(&mut view, &mut sim, up);
        assert_eq!(view.feel, start, "minus wraps to the last and plus back");
    }
    let rows = settings_rows(&view.feel, false);
    assert!(has(&rows, Action::ToggleDebug, "Debug: off"));
    dispatch(&mut view, &mut sim, Action::ToggleDebug);
    assert!(view.debug);
    assert!(has(
        &settings_rows(&view.feel, true),
        Action::ToggleDebug,
        "Debug: on"
    ));
    assert!(has(&rows, Action::KeysPage, "Keys"));
}

#[test]
fn the_key_table_reads_as_the_old_rows() {
    let binds = KEYS.to_vec();
    let rows = keys::page(&binds, Some(1)).flatten();
    assert_eq!(rows[0][0].1, "Keys");
    assert_eq!(rows[1][0].0, Some(Action::KeysReset));
    assert_eq!(rows[1][1].0, Some(Action::KeysDfish));
    let rebinds: Vec<usize> = cells(&rows)
        .iter()
        .filter_map(|(a, _)| match a {
            Some(Action::Rebind(i)) => Some(*i),
            _ => None,
        })
        .collect();
    assert_eq!(rebinds, (0..binds.len()).collect::<Vec<_>>());
    let waiting = cells(&rows)
        .into_iter()
        .find(|(a, _)| *a == Some(Action::Rebind(1)))
        .unwrap();
    assert!(waiting.1.ends_with(": press a key"), "{}", waiting.1);
}

#[test]
fn the_help_table_narrows_by_the_find_text_and_closes_with_a_button() {
    let all = help_page(&KEYS, "", None).flatten();
    assert_eq!(all[0][0].1, "Keys (F1)");
    assert_eq!(all[1][0].0, Some(Action::Edit(Field::HelpFilter)));
    assert!(has(&all, Action::ToggleHelp, "Close"));
    assert!(!has(&all, Action::ClearHelpFilter, "Clear"));
    let narrow = help_page(&KEYS, "zoom", None).flatten();
    assert!(narrow.len() < all.len());
    assert!(
        narrow
            .iter()
            .flatten()
            .any(|c| c.1.to_lowercase().contains("zoom"))
    );
    assert!(has(&narrow, Action::ClearHelpFilter, "Clear"));
    let typing = help_page(&KEYS, "", Some("pa")).flatten();
    assert_eq!(typing[1][0].1, "Find: pa_");
    let none = help_page(&KEYS, "qqqq", None).flatten();
    assert_eq!(none.last().unwrap()[0].1, "No key matches");
}

#[test]
fn the_help_find_is_typed_kept_and_cleared() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    dispatch(&mut view, &mut sim, Action::Edit(Field::HelpFilter));
    assert_eq!(view.editing, Some(Field::HelpFilter));
    view.help_filter = "zoom".into();
    dispatch(&mut view, &mut sim, Action::ClearHelpFilter);
    assert!(view.help_filter.is_empty());
}

#[test]
fn the_needs_page_reads_as_the_planner_rows() {
    assert_eq!(needs_page(None, None).flatten(), planner::rows(None, None));
}

#[test]
fn picking_an_offer_or_an_envoy_sets_it_and_pick_envoy_beats_the_selection() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    let kind = sim::TreatyKind::ALL[1];
    dispatch(&mut view, &mut sim, Action::PickOffer(kind));
    assert_eq!(view.offer, kind);
    if let Some(&last) = View::adults(&sim.world).last() {
        dispatch(&mut view, &mut sim, Action::PickEnvoy(last));
        assert_eq!(view.picked_envoy(&sim.world), Some(last));
    }
}

fn calm_snapshot() -> planner::Snapshot {
    let mut snap = planner::Snapshot::take(&new_sim(1, AREA).world);
    snap.report.beds.dorm_beds = 100;
    snap.report.beds.people = 0;
    snap.report.beds.expected_migrants = 0;
    snap.report.food.days_left = None;
    snap.report.drink.days_left = None;
    snap.report.seats.have = None;
    snap.report.workshops.clear();
    snap.report.stores.clear();
    snap.report.machines.worst_power_percent = None;
    snap.report.machines.water.in_reach = true;
    snap.report.machines.water.pumps_running = snap.report.machines.water.pumps;
    snap.districts.clear();
    snap.spots.starved.clear();
    snap.clothes = planner::Clothes {
        due: 0,
        spare: 0,
        winter: None,
        cold_in: None,
    };
    snap
}

fn tone_rank(tone: Tone) -> u8 {
    match tone {
        Tone::Bad => 0,
        Tone::Warn => 1,
        _ => 2,
    }
}

#[test]
fn the_needs_page_lists_the_worst_need_first_and_keeps_every_fix() {
    let mut snap = calm_snapshot();
    snap.report.beds.dorm_beds = 0;
    snap.report.beds.people = 3;
    snap.report.food.days_left = Some(1);
    snap.report.drink.days_left = Some(3);
    let page = needs_page(Some(&snap), None);
    let Block::Table(_, rows) = &page.blocks[1] else {
        panic!("the needs are a table");
    };
    let ranks: Vec<u8> = rows.iter().map(|r| tone_rank(r.cells[0].tone)).collect();
    assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "{ranks:?}");
    assert_eq!(ranks[0], 0);
    let flat = page.flatten();
    assert_eq!(flat[0][0].1, "Needs (0)");
    for kind in [
        alerts::FixKind::Beds,
        alerts::FixKind::Food,
        alerts::FixKind::Drink,
    ] {
        assert!(
            flat.iter()
                .any(|r| r.contains(&(Some(Action::Fix(kind)), "Fix".to_string()))),
            "{kind:?}"
        );
    }
    assert!(flat.iter().flatten().any(|c| c.1.starts_with("Beds 0/")));
}

#[test]
fn the_next_thing_is_the_top_unmet_need_and_gone_when_none() {
    let mut snap = calm_snapshot();
    assert_eq!(planner::next_need(&snap), None);
    snap.report.drink.days_left = Some(3);
    snap.report.food.days_left = Some(1);
    let (text, fix) = planner::next_need(&snap).expect("a need is unmet");
    assert_eq!(fix, alerts::FixKind::Food);
    assert!(text.starts_with("Food"), "{text}");
}

/// Told a month ahead, not in summer, and not once there are enough.
#[test]
fn too_few_winter_clothes_are_told_before_the_cold() {
    let mut sim = new_sim(1, AREA);
    let text = |sim: &Sim, day: u64| {
        let world = crate::land_shots::later(sim, ("", day, 0)).world;
        let gaps = planner::gaps(&planner::Snapshot::take(&world));
        let mut gaps = gaps.into_iter();
        gaps.find(|g| g.what == alerts::FixKind::WinterClothes)
            .map(|g| g.text)
    };
    let climate = |sim: &mut Sim, temperature| {
        let mut map = sim.world.world_map().clone();
        map.climate = Some(sim::Climate {
            temperature,
            rain: 50,
        });
        sim.world.set_world_map(map);
    };
    climate(&mut sim, 20);
    assert!((60..160).step_by(10).all(|day| text(&sim, day).is_none()));
    climate(&mut sim, 6);
    assert_eq!(text(&sim, 60), None);
    let first = (60..160)
        .find(|&day| text(&sim, day).is_some())
        .expect("a warning");
    let people = sim.world.citizens().len();
    assert_eq!(
        text(&sim, first).unwrap(),
        format!("No winter clothes for {people} citizens, cold in 30 days")
    );
    assert!(text(&sim, first + 30).unwrap().ends_with(", it is cold"));
    let at = sim.world.citizens().iter().next().unwrap().1.pos;
    for _ in 0..people {
        sim.world.submit(Command::AddItem {
            at,
            kind: sim::ItemKind::WinterClothes,
            material: sim::material::CLOTH,
        });
    }
    sim.world.apply_pending();
    assert_eq!(text(&sim, first), None);
}

#[test]
fn a_new_colony_starts_on_advisor_and_paused_and_a_loaded_one_does_not_change() {
    let mut sim = new_sim(1, AREA);
    let old = sim.world.save_bytes();
    let loaded = Sim::running(sim::World::load_bytes(&old).expect("loads"));
    for part in sim::AutoPart::ALL {
        assert_eq!(loaded.world.auto_level(part), sim.world.auto_level(part));
    }
    assert!(!loaded.paused);
    founding::begin(&mut sim);
    assert!(sim.paused);
    for part in sim::AutoPart::ALL {
        assert_eq!(
            sim.world.auto_level(part),
            sim::Preset::Advisor.level_for(part)
        );
    }
    let again = Sim::running(sim::World::load_bytes(&sim.world.save_bytes()).expect("loads"));
    for part in sim::AutoPart::ALL {
        assert_eq!(again.world.auto_level(part), sim.world.auto_level(part));
    }
}

#[test]
fn only_a_new_colony_opens_the_colony_hub_on_needs() {
    assert_eq!(shell_spawn::opening_tabs(false), Hub::first_tabs());
    assert_eq!(
        shell_spawn::opening_tabs(true)[Hub::Colony.index()],
        Panel::Needs
    );
}

#[test]
fn the_storyteller_form_picks_siege_digging_and_can_go_back_to_the_difficulty() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    let rows = storyteller_rows(&sim.world);
    assert!(
        cells(&rows)
            .iter()
            .any(|(_, l)| l == "Siege digging: Level (storyteller)")
    );
    for m in sim::SiegeDig::ALL {
        assert!(has(&rows, Action::SetSiegeDig(Some(m)), m.name()), "{m:?}");
    }
    assert!(has(
        &rows,
        Action::SetSiegeDig(None),
        "Siege digging: follow storyteller"
    ));
    dispatch(
        &mut view,
        &mut sim,
        Action::SetSiegeDig(Some(sim::SiegeDig::Full)),
    );
    sim.world.apply_pending();
    assert_eq!(sim.world.siege_dig(), sim::SiegeDig::Full);
    assert!(
        cells(&storyteller_rows(&sim.world))
            .iter()
            .any(|(_, l)| l == "Siege digging: Full")
    );
    dispatch(&mut view, &mut sim, Action::SetSiegeDig(None));
    sim.world.apply_pending();
    assert_eq!(sim.world.siege_dig(), sim::SiegeDig::Level);
}
