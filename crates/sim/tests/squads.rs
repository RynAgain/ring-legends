use sim::{
    Command, ItemKind, Map, Order, Pos, Rng, Schedule, Slot, Species, Want, World, material,
};

const Z: i32 = 10;

fn world(citizens: i32) -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    for x in 0..citizens {
        w.submit(Command::SpawnCitizen {
            at: Pos::new(x, 6, Z),
        });
    }
    w.apply_pending();
    w
}

fn ids(w: &World) -> Vec<sim::CitizenId> {
    w.citizens().iter().map(|(id, _)| id).collect()
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
    }
}

fn cmd(w: &mut World, c: Command) {
    w.submit(c);
    w.apply_pending();
}

#[test]
fn squads_cap_at_ten_and_can_be_removed_and_renamed() {
    let mut w = world(1);
    for _ in 0..12 {
        cmd(&mut w, Command::AddSquad);
    }
    assert_eq!(w.squads().len(), 10);
    cmd(
        &mut w,
        Command::RenameSquad {
            squad: 2,
            name: "Wardens".into(),
        },
    );
    assert_eq!(w.squads()[2].name, "Wardens");
    cmd(&mut w, Command::RemoveSquad { squad: 2 });
    assert_eq!(w.squads().len(), 9);
    cmd(&mut w, Command::RemoveSquad { squad: 40 });
    assert_eq!(w.squads().len(), 9);
}

#[test]
fn members_cap_at_twelve_and_joining_leaves_the_old_squad() {
    let mut w = world(14);
    cmd(&mut w, Command::AddSquad);
    cmd(&mut w, Command::AddSquad);
    for id in ids(&w) {
        cmd(
            &mut w,
            Command::JoinSquad {
                squad: 0,
                citizen: id,
            },
        );
    }
    assert_eq!(w.squads()[0].members.len(), 12);
    let first = ids(&w)[0];
    cmd(
        &mut w,
        Command::JoinSquad {
            squad: 1,
            citizen: first,
        },
    );
    assert_eq!(w.squads()[0].members.len(), 11);
    assert_eq!(w.squad_of(first), Some(1));
    cmd(&mut w, Command::LeaveSquad { citizen: first });
    assert_eq!(w.squad_of(first), None);
}

#[test]
fn loadout_cycles_and_orders_and_schedules_are_kept() {
    let mut w = world(2);
    cmd(&mut w, Command::AddSquad);
    assert_eq!(w.squads()[0].loadout[0], Want::Nothing);
    cmd(
        &mut w,
        Command::SetLoadout {
            squad: 0,
            slot: Slot::Hand,
            want: Want::Nothing.next(Slot::Hand),
        },
    );
    assert_eq!(w.squads()[0].loadout[0], Want::Any);
    let mut want = Want::Nothing;
    let mut seen = vec![];
    for _ in 0..14 {
        want = want.next(Slot::Hand);
        seen.push(want);
    }
    for want in [
        Want::Kind(ItemKind::Sword),
        Want::Kind(ItemKind::Hammer),
        Want::BestForFoe,
    ] {
        assert!(seen.contains(&want), "{want:?}");
    }
    assert_eq!(seen.iter().filter(|w| **w == Want::Nothing).count(), 2);
    let at = Pos::new(5, 6, Z);
    cmd(
        &mut w,
        Command::SetSchedule {
            squad: 0,
            schedule: Schedule::Station(at),
        },
    );
    cmd(&mut w, Command::OrderAt { squad: 0, at });
    assert_eq!(w.squads()[0].order, Some(Order::Move(at)));
    cmd(
        &mut w,
        Command::OrderSquad {
            squad: 0,
            order: None,
        },
    );
    assert_eq!(w.squads()[0].order, None);
}

#[test]
fn equipping_fetches_and_wears_the_loose_sword() {
    let mut w = world(1);
    let id = ids(&w)[0];
    cmd(&mut w, Command::AddSquad);
    cmd(
        &mut w,
        Command::JoinSquad {
            squad: 0,
            citizen: id,
        },
    );
    cmd(
        &mut w,
        Command::SetLoadout {
            squad: 0,
            slot: Slot::Hand,
            want: Want::Kind(ItemKind::Sword),
        },
    );
    cmd(
        &mut w,
        Command::AddItem {
            at: Pos::new(9, 6, Z),
            kind: ItemKind::Sword,
            material: material::METAL,
        },
    );
    cmd(&mut w, Command::EquipSquad { squad: 0 });
    run(&mut w, 400);
    let worn = &w.citizens().get(id).unwrap().arms.worn;
    assert!(worn.iter().any(|p| p.kind == ItemKind::Sword), "{worn:?}");
    cmd(&mut w, Command::LeaveSquad { citizen: id });
    run(&mut w, 20);
    assert!(w.citizens().get(id).unwrap().arms.worn.is_empty());
}

#[test]
fn tame_animals_join_and_are_pruned_when_gone() {
    let mut w = world(1);
    cmd(&mut w, Command::AddSquad);
    cmd(
        &mut w,
        Command::SpawnTame {
            at: Pos::new(3, 3, Z),
            species: Species::ALL[0],
        },
    );
    let animal = w.animals().iter().map(|(id, _)| id).next().unwrap();
    cmd(
        &mut w,
        Command::SquadAnimal {
            squad: 0,
            animal,
            on: true,
        },
    );
    assert_eq!(w.squads()[0].animals, vec![animal]);
    cmd(
        &mut w,
        Command::SquadAnimal {
            squad: 0,
            animal,
            on: false,
        },
    );
    assert!(w.squads()[0].animals.is_empty());
}

#[test]
fn squads_save_round_trip_and_replay_deterministically() {
    let build = || {
        let mut w = world(4);
        cmd(&mut w, Command::AddSquad);
        for id in ids(&w) {
            cmd(
                &mut w,
                Command::JoinSquad {
                    squad: 0,
                    citizen: id,
                },
            );
        }
        cmd(
            &mut w,
            Command::SetLoadout {
                squad: 0,
                slot: Slot::Head,
                want: Want::Any,
            },
        );
        cmd(
            &mut w,
            Command::SetSchedule {
                squad: 0,
                schedule: Schedule::Train,
            },
        );
        run(&mut w, 200);
        w
    };
    let (a, b) = (build(), build());
    assert_eq!(a.state_hash(), b.state_hash());
    let loaded = World::load_bytes(&a.save_bytes()).unwrap();
    assert_eq!(loaded.squads(), a.squads());
    assert_eq!(loaded.state_hash(), a.state_hash());
    let mut c = a;
    cmd(&mut c, Command::AddSquad);
    assert_ne!(c.state_hash(), b.state_hash());
}
