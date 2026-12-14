use sim::{Area, CARRY, Command, Event, GATHER_REACH, Map, Pos, Rng, World, material};

const Z: i32 = 10;

/// One hauler at the west edge, a stockpile tile at the east edge and
/// stone piles of `amount` at `at`.
fn field(at: &[Pos], amount: u16) -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.submit(Command::SpawnCitizen {
        at: Pos::new(0, 6, Z),
    });
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(15, 6, Z)),
        on: true,
    });
    for &p in at {
        w.submit(Command::AddGoods {
            at: p,
            material: material::STONE,
            amount,
        });
    }
    w.apply_pending();
    w
}

fn hauls(w: &mut World, ticks: u64) -> Vec<u16> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        w.step();
        w.check_invariants().unwrap();
        for e in w.events() {
            if let Event::Hauled { amount, .. } = e {
                out.push(*amount);
            }
        }
    }
    out
}

#[test]
fn a_light_load_picks_up_neighbouring_piles_on_the_way() {
    let at = [Pos::new(5, 5, Z), Pos::new(6, 5, Z), Pos::new(5, 7, Z)];
    let mut w = field(&at, 3);
    assert_eq!(hauls(&mut w, 400), vec![9]);
    assert!(at.iter().all(|p| !w.piles().contains_key(p)));
}

#[test]
fn a_gathered_load_stops_at_a_full_carry() {
    let at = [Pos::new(5, 5, Z), Pos::new(6, 5, Z), Pos::new(7, 5, Z)];
    let mut w = field(&at, 4);
    let first = hauls(&mut w, 400);
    assert_eq!(first[0], CARRY);
    assert_eq!(first.iter().sum::<u16>(), 12);
}

#[test]
fn piles_beyond_reach_are_left_for_another_trip() {
    let far = Pos::new(5 + GATHER_REACH + 1, 5, Z);
    let mut w = field(&[Pos::new(5, 5, Z), far], 3);
    assert_eq!(hauls(&mut w, 600), vec![3, 3]);
}

#[test]
fn cancelling_a_gathered_haul_puts_down_what_is_held() {
    let at = [Pos::new(5, 5, Z), Pos::new(8, 5, Z)];
    let mut w = field(&at, 3);
    let mut picked = false;
    for _ in 0..400 {
        w.step();
        w.check_invariants().unwrap();
        picked = w
            .citizens()
            .iter()
            .any(|(_, c)| c.haul.is_some_and(|h| h.held > 0 && !h.carrying));
        if picked {
            break;
        }
    }
    assert!(picked, "the hauler holds the first pile");
    w.submit(Command::SetStockpile {
        area: Area::single(Pos::new(15, 6, Z)),
        on: false,
    });
    w.step();
    w.check_invariants().unwrap();
    assert!(w.citizens().iter().all(|(_, c)| c.haul.is_none()));
    let total: u16 = w.piles().values().map(|p| p.amount).sum();
    assert_eq!(total, 6);
    assert!(
        w.piles()
            .values()
            .all(|p| p.reserved == 0 && p.incoming == 0)
    );
}
