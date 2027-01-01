//! The Debug panel: off until Settings turns it on, orders the world as
//! commands, and runs time ahead over several frames.

use std::time::{Duration, SystemTime};

use crate::tests::test_view;
use crate::*;
use sim::{DAY_TICKS, DebugEvent};

fn shown(view: &View, sim: &Sim) -> bool {
    view.shown(&sim.world, Action::Panel(Panel::Debug))
}

fn run(view: &mut View, sim: &mut Sim, cheat: Cheat) {
    dispatch(view, sim, Action::Cheat(cheat));
    sim.world.apply_pending();
}

#[test]
fn the_panel_is_off_until_settings_turns_it_on() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    view.panel = Some(Panel::Stock);
    assert!(!shown(&view, &sim));
    dispatch(&mut view, &mut sim, Action::ToggleDebugPanel);
    assert!(shown(&view, &sim));
    view.tool = Tool::Debug(DebugTool::Heal);
    run(&mut view, &mut sim, Cheat::Jump(DAY_TICKS));
    dispatch(&mut view, &mut sim, Action::ToggleDebugPanel);
    assert!(!shown(&view, &sim));
    assert_eq!(view.tool, Tool::Select);
    assert_eq!(view.cheats.jump, None);
}

#[test]
fn buttons_and_map_tools_order_the_world_through_commands() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    let page = debug_page(&sim.world, sim.era, &view.cheats, view.tool, None).flatten();
    let has = |a: Action| page.iter().flatten().any(|c| c.0 == Some(a));
    for event in DebugEvent::ALL {
        let open = sim.world.debug_blocked(event).is_none();
        assert_eq!(has(Action::Cheat(Cheat::Event(event))), open, "{event:?}");
    }
    run(&mut view, &mut sim, Cheat::Reveal);
    assert!(sim.world.debug_used());

    let before = sim.world.citizens().iter().count();
    let at = sim.world.citizens().iter().next().unwrap().1.pos;
    view.tool = Tool::Debug(DebugTool::Citizen);
    let command = view
        .command_in(Some(&sim.world), Area::single(at))
        .expect("an order");
    sim.world.submit(command);
    sim.world.apply_pending();
    assert_eq!(sim.world.citizens().iter().count(), before + 1);
}

#[test]
fn a_jump_spreads_over_frames_and_can_be_stopped() {
    let mut sim = new_sim(1, AREA);
    let mut view = test_view();
    let start = sim.world.tick();
    run(&mut view, &mut sim, Cheat::Jump(5));
    jump_ahead(&mut sim, &mut view, Duration::ZERO);
    assert_eq!(sim.world.tick(), start + 1);
    assert_eq!(view.cheats.jump.map(|j| j.left), Some(4));
    jump_ahead(&mut sim, &mut view, Duration::from_secs(60));
    assert_eq!(sim.world.tick(), start + 5);
    assert_eq!(view.cheats.jump, None);

    run(&mut view, &mut sim, Cheat::Jump(DAY_TICKS));
    jump_ahead(&mut sim, &mut view, Duration::ZERO);
    run(&mut view, &mut sim, Cheat::StopJump);
    jump_ahead(&mut sim, &mut view, Duration::from_secs(60));
    assert_eq!(sim.world.tick(), start + 6);
}

#[test]
fn the_n_key_spawns_a_citizen_only_in_the_arena() {
    for arena in [false, true] {
        let mut app = App::new();
        let sim = new_sim(1, AREA);
        let before = sim.world.citizens().iter().count();
        let mut view = test_view();
        view.hover = Some(sim.world.citizens().iter().next().unwrap().1.pos);
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyN);
        app.insert_resource(sim)
            .insert_resource(view)
            .insert_resource(keys)
            .add_systems(Update, keyboard);
        if arena {
            app.init_resource::<crate::arena::Arena>();
        }
        app.update();
        let mut sim = app.world_mut().resource_mut::<Sim>();
        sim.world.apply_pending();
        let after = sim.world.citizens().iter().count();
        assert_eq!(after, before + usize::from(arena));
    }
}

#[test]
fn a_save_of_a_fort_that_used_the_panel_is_marked_in_the_list() {
    let dir = std::env::temp_dir().join(format!("rl-debug-mark-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut sim = new_sim(1, AREA);
    saves::write(&dir, "clean", &sim.world).unwrap();
    run(&mut test_view(), &mut sim, Cheat::Reveal);
    saves::write(&dir, "used", &sim.world).unwrap();
    let mut listed: Vec<_> = saves::list(&dir)
        .into_iter()
        .map(|s| (s.name, s.debug))
        .collect();
    listed.sort();
    assert_eq!(listed, [("clean".into(), false), ("used".into(), true)]);

    let known = [worlds::Known {
        dir: dir.clone(),
        name: "w".into(),
        saves: saves::list(&dir),
        has_map: false,
        bytes: 0,
        written: SystemTime::now(),
    }];
    let labels: Vec<String> =
        title::entries(&title::Page::World(dir.clone()), &known, SystemTime::now())
            .into_iter()
            .map(|e| e.1)
            .collect();
    assert!(labels.iter().any(|l| l.starts_with("Used (debug used), ")));
    assert!(labels.iter().any(|l| l.starts_with("Clean, ")));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn blocked_reasons_are_found_once_until_the_tick_or_a_command_moves() {
    let sim = new_sim(1, AREA);
    let view = test_view();
    let events = |world: &World, era: u64| {
        let page = debug_page(world, era, &view.cheats, view.tool, None);
        page.lines()
    };
    let first = events(&sim.world, 0);
    let mut other = new_sim(1, AREA).world;
    let at = other.citizens().iter().next().unwrap().1.pos;
    let all = Command::Debug(sim::DebugAction::Kill {
        area: Area::new(Pos::new(0, 0, at.z), Pos::new(4096, 4096, at.z)),
    });
    other.submit(all);
    other.apply_pending();
    // The same colony, tick and command count: nothing is asked again.
    let mut stale = new_sim(1, AREA).world;
    stale.submit(Command::Debug(sim::DebugAction::Jump));
    stale.apply_pending();
    let held = events(&stale, 0);
    assert_eq!(events(&other, 0), held);
    assert_ne!(events(&other, 1), held);
    assert_eq!(events(&sim.world, 0), first);
}
