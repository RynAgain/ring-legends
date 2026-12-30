//! The Rooms tray, the stamp preview's step counts and the Assign to list.

use crate::tests::test_view;
use crate::tools::BuildGroup;
use crate::*;
use sim::{CHUNK, Rng, ZoneKind};

const GROUND: i32 = 10;

fn yard(citizens: i32) -> Sim {
    let mut sim = Sim::running(World::new(Map::layered(2, 2, 1, GROUND, &mut Rng::new(3))));
    sim.world.set_migration(false);
    for i in 0..citizens {
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(CHUNK / 2 + i, CHUNK / 2, GROUND),
        });
    }
    sim.world.apply_pending();
    sim
}

fn index_of(name: &str) -> usize {
    stamps::starter()
        .iter()
        .position(|s| s.name() == name)
        .unwrap_or_else(|| panic!("no starter stamp {name}"))
}

fn at(z: i32) -> Pos {
    Pos::new(CHUNK / 2 + 6, CHUNK / 2 + 6, z)
}

#[test]
fn the_tray_names_every_starter_stamp_in_a_rooms_group() {
    let names: Vec<String> = stamps::starter()
        .iter()
        .map(|s| s.name().to_string())
        .collect();
    assert_eq!(names, stamps::STARTER_NAMES);
    let groups = shell_spawn::tray_groups();
    let rooms: Vec<_> = groups
        .iter()
        .filter(|g| g.name.starts_with("Rooms: "))
        .flat_map(|g| g.buttons.iter())
        .collect();
    assert_eq!(rooms.len(), stamps::starter_count());
    for (action, label) in rooms {
        let Action::Stamp(suggest::Act::Room(i)) = *action else {
            panic!("not a stamp button");
        };
        assert_eq!(*label, stamps::STARTER_NAMES[i]);
        assert!(label.is_ascii());
    }
    assert!(
        shell_spawn::build_strip()
            .contains(&(Action::BuildGroup(Some(BuildGroup::Rooms)), "Rooms"))
    );
}

#[test]
fn the_rooms_buttons_show_in_build_with_all_or_rooms_and_place_the_stamp() {
    let world = new_sim(1, AREA).world;
    let mut view = test_view();
    let temple = Action::Stamp(suggest::Act::Room(index_of("Temple")));
    assert!(!view.shown(&world, temple));
    view.act(Action::Category(Category::Build));
    assert!(view.shown(&world, temple));
    view.act(Action::BuildGroup(Some(BuildGroup::Rooms)));
    assert!(view.shown(&world, temple));
    view.act(Action::BuildGroup(Some(BuildGroup::Water)));
    assert!(!view.shown(&world, temple));
    view.act(Action::BuildGroup(None));
    let mut sim = new_sim(1, AREA);
    dispatch(&mut view, &mut sim, temple);
    assert_eq!(view.tool, Tool::Stamp);
    assert_eq!(view.current_stamp().map(|s| s.name()), Some("Temple"));
    assert!(view.active(temple));
}

#[test]
fn every_starter_stamp_makes_its_zone_on_rock_and_on_open_ground() {
    for stamp in stamps::starter() {
        let kinds: Vec<ZoneKind> = stamp.zones(Pos::new(0, 0, 0)).iter().map(|z| z.1).collect();
        if kinds.is_empty() {
            continue;
        }
        for (z, ground) in [(GROUND - 1, "rock"), (GROUND, "open ground")] {
            let mut sim = yard(1);
            let plan = sim.world.plan_stamp(&stamp, at(z));
            assert!(
                plan.refused().is_empty(),
                "{} on {ground}: {:?}",
                stamp.name(),
                plan.refused()
            );
            sim.world.submit(Command::PlaceStamp {
                stamp: stamp.clone(),
                at: at(z),
                priority: Priority::DEFAULT,
                blueprint: false,
                owner: None,
                material: None,
            });
            sim.world.apply_pending();
            for kind in &kinds {
                assert!(
                    sim.world.zones().iter().any(|(_, zone)| zone.kind == *kind),
                    "{} on {ground} made no {kind:?} zone",
                    stamp.name()
                );
            }
        }
    }
}

#[test]
fn the_preview_line_counts_the_steps_of_every_copy() {
    let sim = yard(1);
    let mut view = test_view();
    view.stamp = index_of("Bedroom");
    view.stamp_tool();
    view.hover = Some(at(GROUND - 1));
    let stamp = view.current_stamp().unwrap().clone();
    let one = sim.world.plan_stamp(&stamp, at(GROUND - 1)).counts;
    let line = hud::stamp_counts(&sim.world, &view).unwrap();
    assert_eq!(line, one.text());
    assert!(line.starts_with("Dig "), "{line}");
    assert!(line.contains("bed 1"), "{line}");
    assert!(hud::status_text(&sim.world, &view).contains(&line));

    let (w, _, _) = stamp.size();
    view.drag_start = Some(at(GROUND - 1));
    view.hover = Some(at(GROUND - 1).offset(2 * w - 1, 0, 0));
    let two = hud::stamp_counts(&sim.world, &view).unwrap();
    assert!(two.contains(&format!("beds {}", 2 * one.beds)), "{two}");
}

#[test]
fn the_preview_line_on_open_ground_counts_walls_a_door_and_a_roof() {
    let sim = yard(1);
    let mut view = test_view();
    view.stamp = index_of("Bedroom");
    view.stamp_tool();
    view.hover = Some(at(GROUND));
    let line = hud::stamp_counts(&sim.world, &view).unwrap();
    assert!(line.contains("walls"), "{line}");
    assert!(line.contains("door 1"), "{line}");
    assert!(line.contains("roof"), "{line}");
    assert!(!line.contains("Dig"), "{line}");
}

fn place_with_bedroom_for(sim: &mut Sim, id: sim::CitizenId) {
    sim.world.submit(Command::PlaceStamp {
        stamp: stamps::starter()[index_of("Bedroom")].clone(),
        at: at(GROUND - 1).offset(10, 0, 0),
        priority: Priority::DEFAULT,
        blueprint: false,
        owner: Some(id),
        material: None,
    });
    sim.world.apply_pending();
}

#[test]
fn placing_a_bedroom_asks_who_gets_it_and_lists_those_without_one_first() {
    let mut sim = yard(3);
    let ids: Vec<_> = hud::citizen_lines(&sim.world, false)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    place_with_bedroom_for(&mut sim, ids[0]);
    assert!(sim.world.bedroom_of(ids[0]).is_some());

    let mut view = test_view();
    view.stamp = index_of("Bedroom");
    view.stamp_tool();
    let area = Area::single(at(GROUND - 1));
    let commands = view.stamp_commands(area);
    view.place_stamps(&mut sim.world, commands);
    assert_eq!(view.panel, Some(Panel::Assign));
    assert!(view.pending.is_some());
    assert_eq!(view.modes().first(), Some(&ui::nav::Mode::Assign));

    let (first, rest) = suggest::assign_order(&sim.world, false);
    assert_eq!(rest, vec![ids[0]]);
    assert_eq!(first.len(), 2);
    let page = panels::side_page(&sim, &view);
    assert_eq!(page.title().as_deref(), Some("Assign to"));
    let mut owners: Vec<Option<Action>> = Vec::new();
    let mut labels = Vec::new();
    for block in &page.blocks {
        match block {
            ui::Block::Table(_, rows) => {
                owners.extend(rows.iter().map(|r| r.action));
                labels.extend(
                    rows.iter()
                        .flat_map(|r| r.cells.iter().map(|c| c.label.clone())),
                );
            }
            ui::Block::Buttons(buttons) => {
                owners.extend(buttons.iter().map(|b| b.action));
                labels.extend(buttons.iter().map(|b| b.label.clone()));
            }
            _ => {}
        }
    }
    owners.retain(|a| matches!(a, Some(Action::StampOwner(_))));
    let want: Vec<Option<Action>> = first
        .iter()
        .chain(&rest)
        .map(|&id| Some(Action::StampOwner(Some(id))))
        .chain([Some(Action::StampOwner(None))])
        .collect();
    assert_eq!(owners, want);
    assert_eq!(labels.last().map(String::as_str), Some("Cancel"));
    assert!(labels.iter().any(|l| l == "Leave for Housing"));

    let zones = sim.world.zones().iter().count();
    dispatch(&mut view, &mut sim, Action::StampOwner(Some(first[1])));
    sim.world.apply_pending();
    assert!(view.pending.is_none());
    assert_eq!(view.panel, None);
    assert_eq!(sim.world.zones().iter().count(), zones + 1);
    assert!(sim.world.bedroom_of(first[1]).is_some());
    assert!(sim.world.bedroom_of(first[0]).is_none());
}

#[test]
fn leaving_it_for_housing_and_stepping_back_both_end_the_prompt() {
    let mut sim = yard(2);
    let mut view = test_view();
    view.stamp = index_of("Office");
    view.stamp_tool();
    let commands = view.stamp_commands(Area::single(at(GROUND - 1)));
    view.place_stamps(&mut sim.world, commands.clone());
    assert_eq!(
        view.pending.as_ref().map(|p| p.kind),
        Some(ZoneKind::Office)
    );
    assert!(view.back());
    assert!(view.pending.is_none() && view.panel.is_none());
    sim.world.apply_pending();
    assert!(
        sim.world
            .zones()
            .iter()
            .all(|(_, z)| z.kind != ZoneKind::Office)
    );

    view.place_stamps(&mut sim.world, commands);
    dispatch(&mut view, &mut sim, Action::StampOwner(None));
    sim.world.apply_pending();
    assert!(
        sim.world
            .zones()
            .iter()
            .any(|(_, z)| z.kind == ZoneKind::Office)
    );
    assert!(view.pending.is_none() && view.panel.is_none());
}

#[test]
fn a_stamp_without_a_bedroom_or_office_places_at_once() {
    let mut sim = yard(1);
    let mut view = test_view();
    view.stamp = index_of("Store room");
    view.stamp_tool();
    let commands = view.stamp_commands(Area::single(at(GROUND - 1)));
    view.place_stamps(&mut sim.world, commands);
    assert!(view.pending.is_none());
    assert_eq!(view.panel, None);
}

#[test]
fn a_drag_up_two_levels_places_the_tower_level_three_high() {
    let mut sim = yard(1);
    let mut view = test_view();
    view.stamp = index_of("Tower level");
    view.stamp_tool();
    view.drag_start = Some(at(GROUND));
    view.hover = Some(at(GROUND + 2));
    let line = hud::stamp_counts(&sim.world, &view).unwrap();
    assert!(line.contains("stairs 2"), "{line}");
    let commands = view.stamp_commands(Area::new(at(GROUND), at(GROUND + 2)));
    let [Command::PlaceStamp { stamp, at: top, .. }] = &commands[..] else {
        panic!("one order: {commands:?}");
    };
    assert_eq!(stamp.size(), (5, 5, 3));
    assert_eq!(top.z, GROUND + 2);
    let plan = sim.world.plan_stamp(stamp, *top);
    assert!(plan.refused().is_empty(), "{:?}", plan.refused());
    view.place_stamps(&mut sim.world, commands);
    sim.world.apply_pending();
    assert!(!sim.world.planned_roofs().is_empty());
}
