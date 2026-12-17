use sim::{
    Area, Command, Event, ItemKind, Map, MaterialId, MechKind, Piece, Pos, Shape, TRAP_DAMAGE,
    TRAP_RESET, Tile, World, material,
};

const Z: i32 = 5;
const LEVER: Pos = Pos::new(1, 1, Z);
/// The three water tiles between the banks.
const SPAN: [Pos; 3] = [Pos::new(5, 1, Z), Pos::new(6, 1, Z), Pos::new(7, 1, Z)];
const WEST: Pos = Pos::new(4, 1, Z);
const EAST: Pos = Pos::new(8, 1, Z);

/// Floor from x 0 to 4 and 8 to 12, 3 tiles deep, with water between, and
/// `folk` citizens on the west bank with food and drink to last.
fn river(folk: i32) -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..3 {
        for x in 0..=12 {
            let tile = if (5..=7).contains(&x) {
                Tile::new(material::WATER, Shape::Liquid)
            } else {
                Tile::new(material::STONE, Shape::Floor)
            };
            map.set(Pos::new(x, y, Z), tile);
        }
    }
    map.reveal_from([Pos::new(0, 0, Z), Pos::new(12, 0, Z)]);
    let mut w = World::new(map);
    for i in 0..folk {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(i, 0, Z),
        });
    }
    for (at, material) in [(0, material::FOOD), (1, material::DRINK)] {
        w.submit(Command::AddGoods {
            at: Pos::new(at, 2, Z),
            material,
            amount: 200,
        });
    }
    w.apply_pending();
    w
}

fn place(w: &mut World, at: Pos, kind: MechKind) {
    w.submit(Command::PlaceMechanism {
        area: Area::single(at),
        kind,
    });
    w.apply_pending();
}

fn span(w: &mut World) {
    w.submit(Command::PlaceMechanism {
        area: Area::new(SPAN[0], SPAN[2]),
        kind: MechKind::Bridge,
    });
    w.apply_pending();
}

fn link(w: &mut World, target: Pos, on: bool) {
    w.submit(Command::LinkLever {
        lever: LEVER,
        target,
        on,
    });
    w.apply_pending();
}

fn pull(w: &mut World) {
    w.submit(Command::PullLever { lever: LEVER });
}

/// Steps until `done` or `ticks` run out, checking invariants every tick.
fn run(w: &mut World, ticks: u64, mut done: impl FnMut(&World) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        w.step();
        events.extend_from_slice(w.events());
        assert_eq!(w.check_invariants(), Ok(()), "tick {}", w.tick());
        if done(w) {
            break;
        }
    }
    events
}

fn spawn_at(w: &mut World, at: Pos) -> sim::CitizenId {
    w.submit(Command::SpawnCitizen { at });
    w.apply_pending();
    w.citizens().iter().find(|(_, c)| c.pos == at).unwrap().0
}

fn shape(w: &World, p: Pos) -> Shape {
    w.map().get(p).unwrap().shape()
}

fn thrown(w: &World) -> bool {
    matches!(w.mechanisms().get(&LEVER), Some(sim::Mech::Lever(l)) if l.thrown)
}

fn wounds(w: &World) -> u8 {
    w.citizens().iter().map(|(_, c)| c.wounds).max().unwrap()
}

#[test]
fn a_bridge_over_water_joins_the_banks_and_raised_leaves_water_again() {
    let mut w = river(1);
    assert!(!w.connected(WEST, EAST));
    span(&mut w);
    assert_eq!(w.mechanisms().len(), 3);
    assert!(SPAN.iter().all(|&p| shape(&w, p) == Shape::Floor));
    assert!(w.connected(WEST, EAST));
    place(&mut w, LEVER, MechKind::Lever);
    for p in SPAN {
        link(&mut w, p, true);
    }
    pull(&mut w);
    run(&mut w, 600, thrown);
    assert!(thrown(&w));
    run(&mut w, 10, |_| false);
    assert!(SPAN.iter().all(|&p| shape(&w, p) == Shape::Liquid));
    assert!(!w.connected(WEST, EAST));
    pull(&mut w);
    run(&mut w, 600, |w| !thrown(w));
    run(&mut w, 10, |_| false);
    assert!(SPAN.iter().all(|&p| shape(&w, p) == Shape::Floor));
    assert!(w.connected(WEST, EAST));
    assert!(w.connected(SPAN[0], SPAN[2]), "lowering joins regions");
}

#[test]
fn pulling_sends_a_citizen_to_the_lever_and_says_so() {
    let mut w = river(1);
    place(&mut w, LEVER, MechKind::Lever);
    pull(&mut w);
    let events = run(&mut w, 600, thrown);
    assert!(events.contains(&Event::LeverPulled { at: LEVER }));
    let (_, c) = w.citizens().iter().next().unwrap();
    assert_eq!(c.pos, LEVER);
    assert!(c.pull.is_none());
}

#[test]
fn a_pull_queued_twice_is_one_pull() {
    let mut w = river(2);
    place(&mut w, LEVER, MechKind::Lever);
    pull(&mut w);
    pull(&mut w);
    run(&mut w, 600, thrown);
    run(&mut w, 300, |_| false);
    assert!(thrown(&w));
}

#[test]
fn a_lever_drives_a_floor_bridge_as_a_drawbridge() {
    let mut w = river(1);
    let gate = Pos::new(3, 1, Z);
    place(&mut w, gate, MechKind::Bridge);
    place(&mut w, LEVER, MechKind::Lever);
    link(&mut w, gate, true);
    assert_eq!(shape(&w, gate), Shape::Floor);
    w.submit(Command::AddGoods {
        at: gate,
        material: material::STONE,
        amount: 2,
    });
    pull(&mut w);
    run(&mut w, 600, thrown);
    run(&mut w, 10, |_| false);
    assert_eq!(shape(&w, gate), Shape::Wall);
    assert_eq!(w.piles().get(&gate), None, "goods were moved off");
    assert_eq!(on_ground(&w, material::STONE), 2);
    pull(&mut w);
    run(&mut w, 600, |w| !thrown(w));
    run(&mut w, 10, |_| false);
    assert_eq!(shape(&w, gate), Shape::Floor);
}

fn on_ground(w: &World, m: MaterialId) -> u32 {
    w.piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

#[test]
fn a_bridge_waits_while_a_citizen_stands_on_it_and_they_step_off() {
    let mut w = river(0);
    span(&mut w);
    place(&mut w, LEVER, MechKind::Lever);
    for p in SPAN {
        link(&mut w, p, true);
    }
    let on = SPAN[1];
    let cid = spawn_at(&mut w, on);
    pull(&mut w);
    let mut rose_with_them_on = false;
    let mut was_on = false;
    run(&mut w, 1500, |w| {
        let c = w.citizens().get(cid).unwrap();
        rose_with_them_on |= shape(w, on) == Shape::Liquid && (c.pos == on || was_on);
        was_on = c.pos == on;
        SPAN.iter().all(|&p| shape(w, p) == Shape::Liquid)
    });
    assert!(!rose_with_them_on);
    assert!(SPAN.iter().all(|&p| shape(&w, p) == Shape::Liquid));
    let c = w.citizens().get(cid).unwrap();
    assert!(w.map().walkable(c.pos));
}

#[test]
fn a_linked_trap_fires_when_the_lever_is_pulled_and_resets() {
    let mut w = river(0);
    let trap = Pos::new(2, 1, Z);
    place(&mut w, trap, MechKind::Trap);
    place(&mut w, LEVER, MechKind::Lever);
    link(&mut w, trap, true);
    let cid = spawn_at(&mut w, trap);
    spawn_at(&mut w, LEVER);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    pull(&mut w);
    let events = run(&mut w, 20, |_| false);
    assert!(events.contains(&Event::TrapSprung { at: trap }));
    assert!(wounds(&w) >= TRAP_DAMAGE, "hurt: {}", wounds(&w));
    let first = w.tick();
    pull(&mut w);
    let again = run(&mut w, 40, |_| false);
    assert!(
        !again.contains(&Event::TrapSprung { at: trap }),
        "still resetting at {}",
        w.tick()
    );
    assert!(w.tick() < first + TRAP_RESET);
}

#[test]
fn an_unlinked_trap_never_fires_for_a_citizen() {
    let mut w = river(0);
    let trap = Pos::new(2, 1, Z);
    place(&mut w, trap, MechKind::Trap);
    for _ in 0..3 {
        spawn_at(&mut w, trap);
    }
    let events = run(&mut w, 500, |_| false);
    assert!(!events.iter().any(|e| matches!(e, Event::TrapSprung { .. })));
    assert_eq!(wounds(&w), 0);
}

#[test]
fn only_bridges_and_traps_can_be_linked() {
    let mut w = river(1);
    place(&mut w, LEVER, MechKind::Lever);
    place(&mut w, Pos::new(2, 2, Z), MechKind::Lever);
    link(&mut w, Pos::new(2, 2, Z), true);
    link(&mut w, Pos::new(3, 2, Z), true);
    let Some(sim::Mech::Lever(l)) = w.mechanisms().get(&LEVER) else {
        panic!("lever")
    };
    assert!(l.links.is_empty());
    place(&mut w, Pos::new(3, 2, Z), MechKind::Trap);
    link(&mut w, Pos::new(3, 2, Z), true);
    assert!(w.linked(Pos::new(3, 2, Z)));
    link(&mut w, Pos::new(3, 2, Z), false);
    assert!(!w.linked(Pos::new(3, 2, Z)));
}

#[test]
fn pieces_do_not_stack_on_taken_tiles() {
    let mut w = river(1);
    place(&mut w, LEVER, MechKind::Lever);
    place(&mut w, LEVER, MechKind::Trap);
    assert_eq!(w.mechanisms().len(), 1);
    w.submit(Command::PlaceFurniture {
        area: Area::single(LEVER),
        furniture: sim::Furniture::Chair,
    });
    w.apply_pending();
    assert!(w.furniture().is_empty());
    place(&mut w, Pos::new(0, 1, Z), MechKind::Trap);
    place(&mut w, Pos::new(9, 9, Z), MechKind::Lever);
    assert_eq!(w.mechanisms().len(), 2, "no lever on a wall");
}

#[test]
fn builders_bring_a_mechanism_and_put_up_a_lever_a_trap_and_a_bridge_from_the_bank() {
    let mut w = river(2);
    let trap = Pos::new(2, 2, Z);
    for (kind, at) in [(MechKind::Lever, LEVER), (MechKind::Trap, trap)] {
        w.submit(Command::PlanMechanism {
            area: Area::single(at),
            kind,
        });
    }
    w.submit(Command::PlanMechanism {
        area: Area::new(SPAN[0], SPAN[2]),
        kind: MechKind::Bridge,
    });
    for _ in 0..5 {
        w.submit(Command::AddItem {
            at: Pos::new(0, 1, Z),
            kind: ItemKind::Mechanism,
            material: material::STONE,
        });
    }
    for (m, amount) in [
        (material::METAL, 1),
        (material::BLOCK, 2),
        (material::WOOD, 1),
    ] {
        w.submit(Command::AddGoods {
            at: Pos::new(3, 2, Z),
            material: m,
            amount,
        });
    }
    w.apply_pending();
    assert_eq!(w.sites().len(), 5);
    let events = run(&mut w, 12_000, |w| w.mechanisms().len() == 5);
    assert_eq!(
        w.mechanisms().len(),
        5,
        "sites left: {:?} piles {:?} items {}",
        w.sites(),
        w.piles(),
        w.items().len()
    );
    assert!(w.sites().is_empty());
    assert!(events.contains(&Event::Built {
        at: SPAN[2],
        piece: Piece::Mechanism(MechKind::Bridge)
    }));
    assert!(w.connected(WEST, EAST));
    assert_eq!(w.items().len(), 0, "the mechanisms were used up");
}

#[test]
fn a_bridge_site_waits_for_a_shore_to_work_from() {
    let mut w = river(1);
    w.submit(Command::PlanMechanism {
        area: Area::single(SPAN[1]),
        kind: MechKind::Bridge,
    });
    w.apply_pending();
    assert_eq!(w.sites().len(), 1);
    run(&mut w, 200, |_| false);
    assert!(w.mechanisms().is_empty());
    assert_eq!(w.sites().len(), 1, "no one can stand beside it");
}

#[test]
fn a_trap_tile_cannot_be_dug_out() {
    let mut w = river(1);
    let trap = Pos::new(2, 1, Z);
    place(&mut w, trap, MechKind::Trap);
    place(&mut w, LEVER, MechKind::Lever);
    link(&mut w, trap, true);
    w.submit(Command::Designate {
        area: Area::single(trap),
        order: sim::DigOrder {
            kind: sim::DigKind::Channel,
            priority: sim::Priority::default(),
            blueprint: false,
            select: sim::Select::All,
        },
    });
    w.apply_pending();
    assert!(w.mechanisms().contains_key(&trap), "digging it is refused");
}

#[test]
fn the_state_hash_and_a_save_hold_mechanisms() {
    let mut w = river(1);
    span(&mut w);
    place(&mut w, LEVER, MechKind::Lever);
    let bare = w.state_hash();
    link(&mut w, SPAN[0], true);
    assert_ne!(w.state_hash(), bare);
    let linked = w.state_hash();
    pull(&mut w);
    run(&mut w, 600, thrown);
    assert_ne!(w.state_hash(), linked);
    let bytes = w.save_bytes();
    let back = World::load_bytes(&bytes).unwrap();
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.mechanisms(), w.mechanisms());
    assert_eq!(back.check_invariants(), Ok(()));
}

const PISTON: Pos = Pos::new(2, 2, Z);

/// A walled yard 13 by 4 of open floor with the lever by the west edge,
/// a piston at `PISTON` facing east, and one citizen at the lever.
fn yard() -> World {
    let mut w = empty_yard();
    spawn_at(&mut w, LEVER);
    w
}

/// The yard without anyone in it.
fn empty_yard() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..4 {
        for x in 0..=12 {
            map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.reveal_from([Pos::new(0, 0, Z)]);
    let mut w = World::new(map);
    for (at, material) in [(0, material::FOOD), (1, material::DRINK)] {
        w.submit(Command::AddGoods {
            at: Pos::new(at, 3, Z),
            material,
            amount: 200,
        });
    }
    w.apply_pending();
    place(&mut w, LEVER, MechKind::Lever);
    place(&mut w, PISTON, MechKind::Piston);
    link(&mut w, PISTON, true);
    w
}

fn configure(w: &mut World, reach: u8, safety: bool) {
    w.submit(Command::SetPiston {
        at: PISTON,
        reach,
        facing: 0,
        safety,
    });
    w.apply_pending();
}

fn extended(w: &World) -> bool {
    matches!(w.mechanisms().get(&PISTON), Some(sim::Mech::Piston(p)) if p.extended)
}

fn zone(n: i32) -> Vec<Pos> {
    (1..=n).map(|k| PISTON.offset(k, 0, 0)).collect()
}

/// Sets the pulled lever to `want`, running until the piston follows.
fn throw(w: &mut World, want: bool) -> Vec<Event> {
    pull(w);
    run(w, 600, |w| extended(w) == want && !w.piston_blocked(PISTON))
}

#[test]
fn a_piston_wall_is_a_wall_and_slides_out_one_to_three_tiles_and_back() {
    for reach in 1..=3 {
        let mut w = yard();
        assert_eq!(shape(&w, PISTON), Shape::Wall);
        configure(&mut w, reach as u8, true);
        let east = Pos::new(11, 1, Z);
        assert!(w.connected(Pos::new(0, 0, Z), east));
        throw(&mut w, true);
        assert!(extended(&w));
        for p in zone(3) {
            let want = if p.x - PISTON.x <= reach {
                Shape::Wall
            } else {
                Shape::Floor
            };
            assert_eq!(shape(&w, p), want, "reach {reach} at {p:?}");
        }
        throw(&mut w, false);
        assert!(!extended(&w));
        assert!(zone(3).iter().all(|&p| shape(&w, p) == Shape::Floor));
        assert!(w.connected(Pos::new(0, 0, Z), east));
    }
}

#[test]
fn extended_piston_tiles_are_walls_for_paths_and_retracting_makes_them_floor() {
    let mut w = yard();
    let (a, b) = (Pos::new(3, 2, Z), Pos::new(4, 2, Z));
    assert!(w.map().walkable(a) && w.map().walkable(b));
    configure(&mut w, 2, true);
    throw(&mut w, true);
    assert!(!w.map().walkable(a) && !w.map().walkable(b));
    assert!(!w.connected(a, Pos::new(0, 0, Z)));
    throw(&mut w, false);
    assert!(w.map().walkable(a) && w.map().walkable(b));
    assert!(w.connected(a, Pos::new(0, 0, Z)));
}

#[test]
fn the_safety_holds_the_piston_back_while_a_citizen_stands_in_the_way() {
    let mut w = yard();
    configure(&mut w, 3, true);
    let cid = spawn_at(&mut w, zone(3)[1]);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    pull(&mut w);
    let mut held = false;
    let events = run(&mut w, 800, |w| {
        let c = w.citizens().get(cid).unwrap();
        if w.piston_blocked(PISTON) {
            assert!(!extended(w), "extended over {:?}", c.pos);
            held = true;
        }
        extended(w)
    });
    assert!(held, "the safety never held it");
    assert!(!extended(&w), "still held while they stand there");
    assert!(w.citizens().get(cid).is_some(), "the citizen lived");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::CitizenDied { .. }))
    );
    assert!(w.gore().is_empty());
}

#[test]
fn with_the_safety_off_a_piston_crushes_the_citizen_and_leaves_gore() {
    let mut w = yard();
    configure(&mut w, 3, false);
    let tile = zone(3)[1];
    let cid = spawn_at(&mut w, tile);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    pull(&mut w);
    let mut events = Vec::new();
    for _ in 0..600 {
        w.step();
        events.extend_from_slice(w.events());
        assert_eq!(w.check_invariants(), Ok(()));
        if extended(&w) {
            break;
        }
    }
    assert!(extended(&w));
    let died = events
        .iter()
        .any(|e| matches!(e, Event::CitizenDied { cause, .. } if *cause == sim::Death::Crushed));
    assert!(died, "{events:?}");
    assert!(w.citizens().get(cid).is_none());
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::PistonMoved { crushed, .. } if *crushed >= 1))
    );
    assert_eq!(w.gore().keys().copied().collect::<Vec<_>>(), vec![tile]);
}

#[test]
fn goods_in_the_zone_end_up_outside_it_and_a_raider_is_crushed() {
    let mut w = yard();
    configure(&mut w, 3, false);
    let tile = zone(3)[2];
    w.submit(Command::AddGoods {
        at: tile,
        material: material::STONE,
        amount: 3,
    });
    w.submit(Command::AddItem {
        at: tile,
        kind: ItemKind::Mechanism,
        material: material::STONE,
    });
    w.apply_pending();
    let before = on_ground(&w, material::STONE);
    throw(&mut w, true);
    assert_eq!(on_ground(&w, material::STONE), before);
    assert!(zone(3).iter().all(|p| w.piles().get(p).is_none()));
    assert!(w.items().iter().all(|(_, i)| !zone(3).contains(&i.at)));
}

#[test]
fn a_piston_is_built_from_a_mechanism_and_one_block_of_any_material_and_cannot_be_dug_under() {
    let mut w = yard();
    let at = Pos::new(8, 1, Z);
    w.submit(Command::PlanMechanism {
        area: Area::single(at),
        kind: MechKind::Piston,
    });
    w.submit(Command::AddItem {
        at: Pos::new(0, 1, Z),
        kind: ItemKind::Mechanism,
        material: material::STONE,
    });
    w.apply_pending();
    run(&mut w, 3000, |w| w.mechanisms().contains_key(&at));
    assert!(
        !w.mechanisms().contains_key(&at),
        "the mechanism alone is too little"
    );
    w.submit(Command::AddGoods {
        at: Pos::new(1, 3, Z),
        material: material::WOOD,
        amount: 1,
    });
    w.apply_pending();
    run(&mut w, 6000, |w| w.mechanisms().contains_key(&at));
    assert!(w.mechanisms().contains_key(&at));
    assert_eq!(shape(&w, at), Shape::Wall);
    configure(&mut w, 3, true);
    throw(&mut w, true);
    let tile = zone(1)[0];
    w.submit(Command::Designate {
        area: Area::single(tile),
        order: sim::DigOrder {
            kind: sim::DigKind::Channel,
            priority: sim::Priority::default(),
            blueprint: false,
            select: sim::Select::All,
        },
    });
    w.apply_pending();
    run(&mut w, 300, |_| false);
    assert_eq!(shape(&w, tile), Shape::Wall, "digging the wall is refused");
    assert!(extended(&w));
}

#[test]
fn a_piston_can_only_be_set_while_drawn_back_and_reach_is_clamped() {
    let mut w = yard();
    configure(&mut w, 9, true);
    let Some(sim::Mech::Piston(p)) = w.mechanisms().get(&PISTON) else {
        panic!()
    };
    assert_eq!(p.reach, sim::PISTON_REACH);
    configure(&mut w, 0, true);
    let Some(sim::Mech::Piston(p)) = w.mechanisms().get(&PISTON) else {
        panic!()
    };
    assert_eq!(p.reach, 1);
    throw(&mut w, true);
    configure(&mut w, 3, false);
    let Some(sim::Mech::Piston(p)) = w.mechanisms().get(&PISTON) else {
        panic!()
    };
    assert!(p.reach == 1 && p.safety, "extended pistons are not edited");
}

#[test]
fn the_state_hash_and_a_save_hold_pistons_and_gore() {
    let mut w = yard();
    configure(&mut w, 3, false);
    let bare = w.state_hash();
    let cid = spawn_at(&mut w, zone(3)[0]);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    pull(&mut w);
    run(&mut w, 600, extended);
    assert_ne!(w.state_hash(), bare);
    assert!(!w.gore().is_empty());
    let back = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.gore(), w.gore());
    assert_eq!(back.mechanisms(), w.mechanisms());
    assert_eq!(back.check_invariants(), Ok(()));
}

#[test]
fn a_child_is_never_sent_to_pull_a_lever() {
    let mut w = empty_yard();
    w.set_people(sim::Register::lineage(3, 6));
    let child = w
        .people()
        .living()
        .into_iter()
        .find(|&id| w.people().get(id).stage(w.people().year) == sim::LifeStage::Child)
        .unwrap();
    w.submit(Command::SpawnPerson {
        at: LEVER,
        person: child,
    });
    w.apply_pending();
    pull(&mut w);
    run(&mut w, 400, |w| !w.citizens().is_empty() && thrown(w));
    assert!(!thrown(&w), "the child pulled it");
    spawn_at(&mut w, Pos::new(3, 3, Z));
    run(&mut w, 800, thrown);
    assert!(thrown(&w), "an adult did");
}

#[test]
fn animals_and_goods_in_every_zone_tile_are_moved_clear_of_the_wall() {
    let mut w = yard();
    configure(&mut w, 3, false);
    for (k, p) in zone(3).into_iter().enumerate() {
        w.submit(Command::AddGoods {
            at: p,
            material: material::STONE,
            amount: 1 + k as u16,
        });
        w.submit(Command::SpawnAnimal {
            at: p,
            species: sim::Species::Fernstag,
        });
    }
    w.apply_pending();
    let before = on_ground(&w, material::STONE);
    let animals = w.animals().iter().count();
    throw(&mut w, true);
    assert_eq!(on_ground(&w, material::STONE), before);
    assert_eq!(w.animals().iter().count(), animals);
    for p in zone(3) {
        assert!(w.piles().get(&p).is_none());
        assert!(w.animals().iter().all(|(_, a)| a.pos != p));
    }
}

#[test]
fn a_piston_zone_stops_at_a_mechanism() {
    let mut w = yard();
    configure(&mut w, 3, true);
    let lever = zone(3)[1];
    place(&mut w, lever, MechKind::Lever);
    throw(&mut w, true);
    assert_eq!(shape(&w, zone(3)[0]), Shape::Wall);
    assert!(
        w.mechanisms().contains_key(&lever),
        "the lever is untouched"
    );
    assert_eq!(shape(&w, lever), Shape::Floor);
    assert_eq!(shape(&w, zone(3)[2]), Shape::Floor);
}

/// One piston scenario played start to finish: a held pull, then the
/// citizen steps clear and the wall slides out.
fn piston_run() -> (u64, Vec<Event>) {
    let mut w = yard();
    configure(&mut w, 3, true);
    let cid = spawn_at(&mut w, zone(3)[1]);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    pull(&mut w);
    let events = run(&mut w, 1200, |_| false);
    (w.state_hash(), events)
}

#[test]
fn a_piston_scenario_plays_out_the_same_every_time_whatever_the_thread() {
    let first = piston_run();
    for _ in 0..20 {
        assert_eq!(piston_run(), first);
    }
    let there = std::thread::spawn(piston_run).join().unwrap();
    assert_eq!(there, first);
}

/// A corridor three tiles wide from x 0 to 12, with an alcove under x 3
/// for a piston, a lever at its west end and food for the citizens.
fn corridor() -> World {
    let mut map = Map::new(1, 1, 1, Tile::new(material::STONE, Shape::Wall));
    for y in 0..3 {
        for x in 0..=12 {
            map.set(Pos::new(x, y, Z), Tile::new(material::STONE, Shape::Floor));
        }
    }
    map.set(Pos::new(3, 3, Z), Tile::new(material::STONE, Shape::Floor));
    map.reveal_from([Pos::new(0, 0, Z)]);
    let mut w = World::new(map);
    for (at, material) in [(0, material::FOOD), (1, material::DRINK)] {
        w.submit(Command::AddGoods {
            at: Pos::new(at, 0, Z),
            material,
            amount: 200,
        });
    }
    w.apply_pending();
    place(&mut w, LEVER, MechKind::Lever);
    w
}

/// Sends a lone citizen from the west end to dig out the wall at the east
/// end, and says whether they set foot on `tile` on the way.
fn walks_over(w: &mut World, tile: Pos) -> bool {
    let cid = spawn_at(w, Pos::new(0, 2, Z));
    w.submit(Command::Designate {
        area: Area::single(Pos::new(13, 2, Z)),
        order: sim::DigOrder::new(sim::DigKind::Floor),
    });
    w.apply_pending();
    let mut stepped = false;
    run(w, 600, |w| {
        let c = w.citizens().get(cid).unwrap();
        stepped |= c.pos == tile;
        c.pos.x >= 12
    });
    assert!(w.citizens().get(cid).unwrap().pos.x >= 12, "got across");
    stepped
}

fn alcove_piston(w: &mut World, reach: u8) {
    let at = Pos::new(3, 3, Z);
    place(w, at, MechKind::Piston);
    w.submit(Command::SetPiston {
        at,
        reach,
        facing: 3,
        safety: true,
    });
    w.apply_pending();
    link(w, at, true);
}

#[test]
fn citizens_go_round_the_reach_of_a_linked_piston() {
    let mut w = corridor();
    alcove_piston(&mut w, 1);
    assert!(!walks_over(&mut w, Pos::new(3, 2, Z)));
}

#[test]
fn citizens_cross_a_linked_pistons_reach_when_there_is_no_other_way() {
    let mut w = corridor();
    alcove_piston(&mut w, 3);
    assert!(walks_over(&mut w, Pos::new(3, 2, Z)));
}

#[test]
fn a_piston_no_lever_drives_is_not_shunned() {
    let mut w = corridor();
    let at = Pos::new(3, 3, Z);
    place(&mut w, at, MechKind::Piston);
    w.submit(Command::SetPiston {
        at,
        reach: 1,
        facing: 3,
        safety: true,
    });
    w.apply_pending();
    assert!(walks_over(&mut w, Pos::new(3, 2, Z)));
}

#[test]
fn citizens_go_round_a_linked_trap_but_not_an_unlinked_one() {
    let trap = Pos::new(3, 2, Z);
    let mut w = corridor();
    place(&mut w, trap, MechKind::Trap);
    link(&mut w, trap, true);
    assert!(!walks_over(&mut w, trap));
    let mut w = corridor();
    place(&mut w, trap, MechKind::Trap);
    assert!(walks_over(&mut w, trap));
}

/// Crushes a citizen on the second tile of the yard piston's reach, draws
/// the piston back, and gives the tile.
fn crush_one(w: &mut World) -> Pos {
    configure(w, 3, false);
    let tile = zone(3)[1];
    let cid = spawn_at(w, tile);
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    throw(w, true);
    throw(w, false);
    assert_eq!(w.gore().keys().copied().collect::<Vec<_>>(), vec![tile]);
    tile
}

fn mark_gore(w: &mut World, at: Pos, on: bool) {
    w.submit(Command::MarkGore {
        area: Area::single(at),
        on,
    });
    w.apply_pending();
}

#[test]
fn gore_fades_after_a_season() {
    let mut w = yard();
    let tile = crush_one(&mut w);
    let left = sim::GORE_FADE - (w.tick() - w.gore()[&tile]);
    run(&mut w, left - 2 * sim::DAY_TICKS, |_| false);
    assert!(w.gore().contains_key(&tile), "still there a day early");
    run(&mut w, 4 * sim::DAY_TICKS, |_| false);
    assert!(w.gore().is_empty(), "washed away after a season");
}

#[test]
fn a_clean_order_sends_a_citizen_to_scrub_the_gore_away() {
    let mut w = yard();
    let tile = crush_one(&mut w);
    mark_gore(&mut w, tile, true);
    assert!(w.scrub_marks().contains(&tile));
    run(&mut w, 900, |w| w.gore().is_empty());
    assert!(w.gore().is_empty(), "scrubbed");
    assert!(w.scrub_marks().is_empty());
    assert!(w.citizens().iter().all(|(_, c)| c.clean.is_none()));
}

#[test]
fn scrubbing_takes_time_once_the_cleaner_is_on_the_tile() {
    let mut w = yard();
    let tile = crush_one(&mut w);
    mark_gore(&mut w, tile, true);
    run(&mut w, 900, |w| {
        w.citizens()
            .iter()
            .any(|(_, c)| c.clean.is_some_and(|k| k.at == c.pos))
    });
    assert!(w.gore().contains_key(&tile));
    for _ in 0..5 {
        w.step();
    }
    assert!(w.gore().contains_key(&tile), "still scrubbing");
}

#[test]
fn without_a_clean_order_the_gore_stays_and_an_order_can_be_taken_back() {
    let mut w = yard();
    let tile = crush_one(&mut w);
    run(&mut w, 900, |_| false);
    assert!(w.gore().contains_key(&tile));
    mark_gore(&mut w, tile, true);
    mark_gore(&mut w, tile, false);
    assert!(w.scrub_marks().is_empty());
    run(&mut w, 900, |_| false);
    assert!(w.gore().contains_key(&tile));
}

#[test]
fn only_gore_tiles_can_be_marked_and_hauling_citizens_do_the_cleaning() {
    let mut w = yard();
    let tile = crush_one(&mut w);
    mark_gore(&mut w, Pos::new(6, 1, Z), true);
    assert!(w.scrub_marks().is_empty(), "no gore there");
    let (cid, _) = w.citizens().iter().next().unwrap();
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::NONE,
    });
    mark_gore(&mut w, tile, true);
    run(&mut w, 900, |_| false);
    assert!(w.gore().contains_key(&tile), "nobody holds the labor");
    w.submit(Command::SetLabors {
        citizen: cid,
        labors: sim::Labors::HAULING,
    });
    run(&mut w, 900, |w| w.gore().is_empty());
    assert!(w.gore().is_empty());
}

#[test]
fn gore_orders_and_cleaners_are_in_the_hash_and_the_save() {
    let mut w = yard();
    let tile = crush_one(&mut w);
    let plain = w.state_hash();
    mark_gore(&mut w, tile, true);
    assert_ne!(w.state_hash(), plain, "an order changes the hash");
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.state_hash(), w.state_hash());
    assert!(loaded.scrub_marks().contains(&tile));
    run(&mut w, 40, |w| {
        w.citizens().iter().any(|(_, c)| c.clean.is_some())
    });
    assert!(w.citizens().iter().any(|(_, c)| c.clean.is_some()));
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.state_hash(), w.state_hash());
    assert!(loaded.citizens().iter().any(|(_, c)| c.clean.is_some()));
}

#[test]
fn a_piston_costs_a_mechanism_and_one_unit_of_any_building_material() {
    let cost = Piece::Mechanism(MechKind::Piston).cost();
    assert_eq!(Piece::Mechanism(MechKind::Piston).units(), 1);
    assert_eq!(cost.len(), 1);
    for m in sim::BUILD_MATERIALS {
        assert!(cost[0].materials.contains(&m), "{m} is not accepted");
    }
}
