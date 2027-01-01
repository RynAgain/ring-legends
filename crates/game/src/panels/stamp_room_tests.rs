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

const MENU: Action = Action::Stamp(suggest::Act::Menu);

fn own_stamp(name: &str) -> sim::Stamp {
    sim::Stamp::from_text(&format!("stamp {name}\nlevel 0\nmmm\n")).unwrap()
}

/// The list's rows: what each picks and how it reads.
fn menu_rows(sim: &Sim, view: &View) -> Vec<(usize, String)> {
    let mut rows = Vec::new();
    for block in panels::side_page(sim, view).blocks {
        if let ui::Block::Table(_, table) = block {
            for row in table {
                let Some(Action::Stamp(suggest::Act::Choose(i))) = row.action else {
                    panic!("a row that picks nothing: {row:?}");
                };
                rows.push((i, row.flat.unwrap().1));
            }
        }
    }
    rows
}

fn sections(sim: &Sim, view: &View) -> Vec<String> {
    panels::side_page(sim, view)
        .blocks
        .into_iter()
        .filter_map(|b| match b {
            ui::Block::Section(name) => Some(name),
            _ => None,
        })
        .collect()
}

#[test]
fn the_current_stamp_button_opens_and_closes_the_list() {
    let mut sim = yard(1);
    let mut view = test_view();
    assert!(!view.shown(&sim.world, MENU));
    view.stamp_tool();
    assert!(view.shown(&sim.world, MENU));
    assert!(shell_spawn::TRAY_OPTIONS.iter().any(|o| o.0 == MENU));
    assert!(
        !shell_spawn::TRAY_OPTIONS
            .iter()
            .any(|o| o.0 == Action::NextStamp)
    );
    let label = systems::bar_label(&sim, &view, MENU).unwrap();
    assert!(label.starts_with("Stamp: Bedroom "), "{label}");
    dispatch(&mut view, &mut sim, MENU);
    assert_eq!(view.panel, Some(Panel::StampPick));
    assert_eq!(view.stamp, 0, "opening steps nothing");
    dispatch(&mut view, &mut sim, MENU);
    assert_eq!(view.panel, None);
}

#[test]
fn every_stamp_is_listed_once_and_your_own_under_yours() {
    let sim = yard(1);
    let mut view = test_view();
    view.stamp_tool();
    view.panel = Some(Panel::StampPick);
    let built_in = stamps::STARTER_SECTIONS.map(|s| s.0.to_string()).to_vec();
    assert_eq!(sections(&sim, &view), built_in, "no empty Yours heading");

    view.stamps.push(own_stamp("Pantry"));
    let mut with_own = built_in;
    with_own.push("Yours".into());
    assert_eq!(sections(&sim, &view), with_own);
    let rows = menu_rows(&sim, &view);
    let mut picks: Vec<usize> = rows.iter().map(|r| r.0).collect();
    picks.sort_unstable();
    assert_eq!(picks, (0..view.stamps.len()).collect::<Vec<_>>());
    for (i, text) in &rows {
        let stamp = &view.stamps[*i];
        let want = format!("{} {}", stamp.name(), stamps::size_words(stamp));
        assert!(text.starts_with(&want), "{text}");
        assert_eq!(text.ends_with(" chosen"), *i == view.stamp, "{text}");
    }
    assert_eq!(rows.last().unwrap().1, "Pantry 3x1");
}

#[test]
fn a_pick_sets_the_stamp_closes_the_list_and_keeps_the_tool() {
    for tool in [Tool::Stamp, Tool::FillArea] {
        let mut sim = yard(1);
        let mut view = test_view();
        view.tool = tool;
        dispatch(&mut view, &mut sim, MENU);
        let temple = index_of("Temple");
        dispatch(
            &mut view,
            &mut sim,
            Action::Stamp(suggest::Act::Choose(temple)),
        );
        assert_eq!((view.stamp, view.tool, view.panel), (temple, tool, None));
    }
}

#[test]
fn a_pick_with_a_fill_box_down_plans_the_picked_stamp() {
    let mut sim = yard(1);
    let mut view = test_view();
    view.tool = Tool::FillArea;
    view.fill
        .pick(Area::new(at(GROUND), at(GROUND).offset(20, 20, 0)));
    let fill = |view: &mut View, world: &World| {
        let stamp = view.stamps.get(view.stamp);
        view.fill.refresh(world, stamp);
        view.fill.total()
    };
    let bedrooms = fill(&mut view, &sim.world);
    dispatch(&mut view, &mut sim, MENU);
    let temple = Action::Stamp(suggest::Act::Choose(index_of("Temple")));
    dispatch(&mut view, &mut sim, temple);
    let temples = fill(&mut view, &sim.world);
    assert!(temples < bedrooms, "{temples} of {bedrooms}");
}

#[test]
fn the_next_click_on_the_map_places_the_picked_stamp() {
    let mut sim = yard(1);
    let mut view = test_view();
    view.stamp_tool();
    let temple = index_of("Temple");
    dispatch(&mut view, &mut sim, MENU);
    dispatch(
        &mut view,
        &mut sim,
        Action::Stamp(suggest::Act::Choose(temple)),
    );
    let placed = view.stamp_commands(Area::single(at(GROUND)));
    let [Command::PlaceStamp { stamp, .. }] = &placed[..] else {
        panic!("{placed:?}");
    };
    assert_eq!(stamp.name(), "Temple");
}

#[test]
fn stepping_back_closes_the_list_and_changes_nothing() {
    let mut sim = yard(1);
    let mut view = test_view();
    view.tool = Tool::FillArea;
    let area = Area::single(at(GROUND));
    view.fill.pick(area);
    view.stamp = index_of("Office");
    dispatch(&mut view, &mut sim, MENU);
    assert_eq!(view.modes().first(), Some(&ui::nav::Mode::StampMenu));
    dispatch(&mut view, &mut sim, Action::Back);
    assert_eq!(view.panel, None);
    assert_eq!(view.stamp, index_of("Office"));
    assert_eq!(view.tool, Tool::FillArea);
    assert_eq!(view.fill.area, Some(area));
}

#[test]
fn a_rotated_stamp_still_shows_as_current() {
    let sim = yard(1);
    let mut view = test_view();
    view.stamp = index_of("Bedroom row");
    view.stamp_tool();
    let (w, h, _) = view.current_stamp().unwrap().size();
    assert_ne!(w, h);
    view.act(Action::RotateStamp);
    view.panel = Some(Panel::StampPick);
    let chosen: Vec<_> = menu_rows(&sim, &view)
        .into_iter()
        .filter(|r| r.1.ends_with("chosen"))
        .collect();
    let want = format!("Bedroom row {h}x{w} chosen");
    assert_eq!(chosen, vec![(index_of("Bedroom row"), want)]);
}

#[test]
fn no_built_in_name_size_or_mark_is_cut_in_the_narrowest_panel() {
    let sim = yard(1);
    let mut view = test_view();
    view.stamp_tool();
    view.panel = Some(Panel::StampPick);
    let room = ui::shell::Layout::compute(Vec2::new(853.0, 480.0), 44.0, 140.0).hub_room();
    for i in 0..stamps::starter_count() {
        view.stamp = i;
        let name = view.stamps[i].name().to_string();
        let lines = panels::side_page(&sim, &view).lines_in(room);
        let row = lines
            .iter()
            .find(|l| l.cells[0].label == name)
            .expect("a row for every built-in stamp");
        for (j, cell) in row.cells.iter().enumerate() {
            assert_eq!(ui::fit::shown_label(row, j, false, false), cell.label);
        }
    }
}

#[test]
fn the_open_list_keeps_clicks_and_the_wheel_off_the_map() {
    use bevy::picking::hover::Hovered;
    let mut app = App::new();
    let mut view = test_view();
    view.stamp_tool();
    app.insert_resource(view)
        .init_resource::<ButtonInput<MouseButton>>()
        .add_systems(Update, suggest::stamp_menu);
    let frame = app
        .world_mut()
        .spawn((shell_spawn::SidePanel, Hovered(false)))
        .id();
    let opener = app.world_mut().spawn((UiButton(MENU), Hovered(false))).id();
    let run = |app: &mut App, over: Option<Entity>, click: bool| {
        for e in [frame, opener] {
            app.world_mut()
                .entity_mut(e)
                .insert(Hovered(over == Some(e)));
        }
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.clear();
        if click {
            mouse.press(MouseButton::Left);
        }
        app.world_mut().resource_mut::<View>().pointer_on_ui = false;
        app.update();
        let view = app.world().resource::<View>();
        (view.panel.is_some(), view.pointer_on_ui)
    };
    assert_eq!(run(&mut app, None, true), (false, false), "nothing open");
    app.world_mut().resource_mut::<View>().panel = Some(Panel::StampPick);
    assert_eq!(run(&mut app, None, false), (true, false), "the map zooms");
    assert_eq!(run(&mut app, Some(frame), false), (true, true));
    assert_eq!(run(&mut app, Some(frame), true), (true, true));
    assert_eq!(run(&mut app, Some(opener), true), (true, true));
    assert_eq!(run(&mut app, None, true), (false, true), "swallowed");
    app.world_mut().resource_mut::<View>().panel = Some(Panel::StampPick);
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.release_all();
    mouse.clear();
    mouse.press(MouseButton::Right);
    app.world_mut().resource_mut::<View>().pointer_on_ui = false;
    app.update();
    let view = app.world().resource::<View>();
    assert!(view.pointer_on_ui, "a right click inspects nothing");
    let mouse = app
        .world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .into_inner();
    mouse.release_all();
    mouse.clear();
    let mut view = app.world_mut().resource_mut::<View>();
    view.tool = Tool::Dig(sim::DigKind::Floor);
    assert_eq!(run(&mut app, None, false), (false, false));
}

#[test]
fn a_dig_drag_marks_only_the_tiles_that_would_leak_or_flood() {
    use sim::{DigKind, Shape, Tile, material};
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    map.set(Pos::new(3, 3, 5), Tile::new(material::WATER, Shape::Liquid));
    let world = World::new(map);
    let wet: Vec<Pos> = crate::systems::wet_digs(
        &world,
        DigKind::Floor,
        Pos::new(1, 3, 4),
        Pos::new(5, 4, 4),
        4,
    )
    .collect();
    assert_eq!(wet, [Pos::new(3, 3, 4)], "the diagonals stay dry");
}

#[test]
fn a_stamp_or_dig_drag_that_water_would_reach_says_flood_warning_wherever_the_pointer_is() {
    use sim::{Cell, DigKind, Shape, Stamp, Tile, material};
    let rock = || Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    let water = Tile::new(material::WATER, Shape::Liquid);
    let dig = |x, z| {
        let mut cell = Cell::at(x, 0, z);
        cell.dig = Some(DigKind::Floor);
        cell
    };
    let mut view = test_view();
    view.stamps = vec![
        Stamp::new(
            "Two",
            [0, -1].iter().flat_map(|&z| (0..3).map(move |x| dig(x, z))),
        )
        .unwrap(),
    ];
    view.stamp = 0;
    view.tool = Tool::Stamp;
    view.z = 4;
    let p = Pos::new(3, 3, 4);
    view.hover = Some(p);
    let said = |map: Map, view: &View| -> Vec<String> {
        ui::map::hover_lines(&Sim::running(World::new(map)), view)
            .into_iter()
            .filter(|l| l.warn)
            .map(|l| l.text)
            .collect()
    };
    assert_eq!(said(rock(), &view), Vec::<String>::new());
    // Beside the far end of the stamp, and only of its lower level.
    for wet in [Pos::new(6, 3, 4), Pos::new(2, 3, 3)] {
        let mut map = rock();
        map.set(wet, water);
        assert_eq!(said(map, &view), ["Flood warning"], "{wet:?}");
    }
    let mut map = rock();
    map.set(
        Pos::new(7, 3, 4),
        Tile::new(material::DEEP_ROCK, Shape::Wall),
    );
    assert_eq!(said(map, &view), ["Too close to magma or a cavern"]);

    view.tool = Tool::Dig(DigKind::Floor);
    view.drag_start = Some(Pos::new(1, 3, 4));
    view.hover = Some(Pos::new(8, 3, 4));
    assert_eq!(said(rock(), &view), Vec::<String>::new());
    let mut map = rock();
    map.set(Pos::new(4, 3, 5), water);
    assert_eq!(said(map, &view), ["Flood warning"]);
}
