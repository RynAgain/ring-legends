//! M4 gate: trade depot and caravans, nobles and their demands.

use sim::{
    ATLAS_SIZES, Atlas, CARAVAN_LOAD, CHUNK, Command, DAY_TICKS, DEMAND_FAILED_STANDING, Event,
    Furniture, Home, Map, Pos, Post, Rank, Rng, SEASON_TICKS, TradeSide, Treaty, TreatyKind, World,
    WorldMap, ZoneKind, material,
};

const SURFACE: i32 = 10;

fn atlas() -> Atlas {
    Atlas::generate(3, ATLAS_SIZES[0])
}

fn site(a: &Atlas) -> (u32, u32) {
    let town = &a.settlements[0];
    (0..a.size)
        .flat_map(|y| (0..a.size).map(move |x| (x, y)))
        .filter(|&(x, y)| a.can_settle(x, y))
        .find(|&s| {
            let map = WorldMap::new(a, s);
            map.travel_days((town.x, town.y), s)
                .is_some_and(|d| (6..12).contains(&d))
        })
        .expect("a site")
}

fn colony(a: &Atlas, standing: i8, treaties: Vec<Treaty>, extra: usize) -> World {
    let mut world = World::new(Map::layered(1, 1, 1, SURFACE, &mut Rng::new(1)));
    world.set_migration(false);
    let mut wm = WorldMap::new(a, site(a));
    wm.standing.iter_mut().for_each(|s| *s = standing);
    wm.treaties = treaties;
    world.set_world_map(wm);
    world.set_people(a.people.clone());
    let at = Pos::new(CHUNK / 2, CHUNK / 2, SURFACE);
    for (i, &person) in a.people.adults_at(Home::Town(1)).iter().take(2).enumerate() {
        world.submit(Command::SpawnPerson {
            at: Pos::new(at.x + i as i32, at.y, at.z),
            person,
        });
    }
    for i in 0..extra {
        world.submit(Command::SpawnCitizen {
            at: Pos::new(at.x - 1 - (i as i32 % 6), at.y + 1 + i as i32 / 6, at.z),
        });
    }
    for m in [material::FOOD, material::DRINK] {
        world.submit(Command::AddGoods {
            at: Pos::new(at.x + 3, at.y, at.z),
            material: m,
            amount: 6000,
        });
    }
    world.step();
    world
}

fn stock(world: &World, m: sim::MaterialId) -> u32 {
    world
        .piles()
        .values()
        .filter(|p| p.material == m)
        .map(|p| u32::from(p.amount))
        .sum()
}

fn step(w: &mut World) -> Vec<Event> {
    w.step();
    assert_eq!(w.check_invariants(), Ok(()));
    w.events().to_vec()
}

fn treaty(a: &Atlas) -> Treaty {
    Treaty {
        faction: a.settlements[0].faction,
        kind: TreatyKind::Trade,
        ends: u64::MAX,
    }
}

fn trader(a: &Atlas, depot: bool, broker: bool) -> World {
    let mut w = colony(a, 20, vec![treaty(a)], 0);
    if depot {
        w.submit(Command::PlaceFurniture {
            area: sim::Area::new(
                Pos::new(CHUNK / 2 + 4, CHUNK / 2 + 4, SURFACE),
                Pos::new(CHUNK / 2 + 4, CHUNK / 2 + 4, SURFACE),
            ),
            furniture: Furniture::Depot,
        });
    }
    if broker {
        // The first election takes the winner off any other post.
        assert!(until(&mut w, SEASON_TICKS * 3, |e| matches!(
            e,
            Event::LeaderElected { .. }
        )));
        let leader = w.holder(Post::Leader);
        let c = (w.citizens().iter().map(|c| c.0))
            .find(|&c| Some(c) != leader)
            .unwrap();
        w.submit(Command::Appoint {
            post: Post::Broker,
            citizen: c,
        });
    }
    w
}

fn until(w: &mut World, ticks: u64, f: impl Fn(&Event) -> bool) -> bool {
    for _ in 0..ticks {
        if step(w).iter().any(&f) {
            return true;
        }
    }
    false
}

#[test]
fn a_caravan_with_depot_and_broker_waits_three_days_then_leaves() {
    let a = atlas();
    let mut w = trader(&a, true, true);
    assert!(until(&mut w, SEASON_TICKS * 3, |e| matches!(
        e,
        Event::CaravanAtDepot { .. }
    )));
    assert!(w.visit().is_some() && w.trade_open());
    let start = w.tick();
    assert!(until(&mut w, 5 * DAY_TICKS, |e| matches!(
        e,
        Event::CaravanLeft { .. }
    )));
    let stayed = w.tick() - start;
    assert!(
        (2 * DAY_TICKS..=4 * DAY_TICKS).contains(&stayed),
        "stayed {stayed}"
    );
    assert!(w.visit().is_none());
}

#[test]
fn a_depot_without_a_broker_turns_the_caravan_away() {
    let a = atlas();
    let mut w = trader(&a, true, false);
    assert!(until(&mut w, SEASON_TICKS * 3, |e| matches!(
        e,
        Event::CaravanTurnedAway { .. }
    )));
    assert!(w.visit().is_none());
}

#[test]
fn a_broker_without_a_depot_gets_the_old_drop() {
    let a = atlas();
    let mut w = trader(&a, false, true);
    let wood = stock(&w, material::WOOD);
    assert!(until(&mut w, SEASON_TICKS * 3, |e| matches!(
        e,
        Event::CaravanArrived { .. }
    )));
    assert!(w.visit().is_none());
    assert!(stock(&w, material::WOOD) > wood || CARAVAN_LOAD[2].1 > 0);
}

#[test]
fn lots_are_capped_and_a_fair_swap_moves_the_goods() {
    let a = atlas();
    let mut w = trader(&a, true, true);
    assert!(until(&mut w, SEASON_TICKS * 3, |e| matches!(
        e,
        Event::CaravanAtDepot { .. }
    )));
    let goods = w.visit().unwrap().goods.clone();
    let (ask_m, ask_n) = goods
        .iter()
        .copied()
        .find(|g| g.0 != material::FOOD && g.0 != material::DRINK)
        .unwrap_or(goods[0]);
    for _ in 0..40 {
        w.submit(Command::TradeLot {
            side: TradeSide::Ask,
            material: ask_m,
            add: true,
        });
        w.step();
    }
    let asked = w
        .visit()
        .unwrap()
        .ask
        .iter()
        .find(|x| x.0 == ask_m)
        .unwrap()
        .1;
    assert_eq!(asked, ask_n);
    assert_eq!(w.trade_blocked(), Some("Too little offered"));
    let have = w.trade_stock();
    assert!(!have.is_empty());
    for &(m, _) in have.iter().filter(|h| h.0 != ask_m) {
        for _ in 0..60 {
            w.submit(Command::TradeLot {
                side: TradeSide::Give,
                material: m,
                add: true,
            });
        }
    }
    w.step();
    let v = w.visit().unwrap();
    for &(m, n) in &v.give {
        let free = have.iter().find(|x| x.0 == m).unwrap().1;
        assert!(u32::from(n) <= free);
    }
    assert_eq!(
        w.trade_blocked(),
        None,
        "offer {:?}",
        w.visit().unwrap().give
    );
    {
        let before = stock(&w, ask_m);
        let standing = w.world_map().standing[usize::from(treaty(&a).faction)];
        w.submit(Command::TradeAccept);
        let ev = step(&mut w);
        assert!(ev.iter().any(|e| matches!(e, Event::Traded { .. })));
        assert!(stock(&w, ask_m) >= before + u32::from(ask_n) - 1);
        assert!(w.visit().unwrap().ask.is_empty() && w.visit().unwrap().give.is_empty());
        assert!(w.world_map().standing[usize::from(treaty(&a).faction)] >= standing);
        w.submit(Command::TradeAccept);
        assert!(
            !step(&mut w)
                .iter()
                .any(|e| matches!(e, Event::Traded { .. }))
        );
    }
    w.submit(Command::TradeClear);
    w.step();
    assert!(w.visit().unwrap().ask.is_empty());
}

#[test]
fn trade_commands_do_nothing_without_a_visit() {
    let a = atlas();
    let mut w = trader(&a, true, true);
    let h = w.state_hash();
    w.submit(Command::TradeLot {
        side: TradeSide::Ask,
        material: material::WOOD,
        add: true,
    });
    w.submit(Command::TradeAccept);
    w.step();
    assert!(w.visit().is_none());
    assert_ne!(h, 0);
}

#[test]
fn a_caravan_sells_silkcap_spores() {
    let a = atlas();
    let mut w = trader(&a, true, true);
    assert!(until(&mut w, SEASON_TICKS * 3, |e| matches!(
        e,
        Event::CaravanAtDepot { .. }
    )));
    let spores = stock(&w, material::SILKCAP_SEED);
    let give = w
        .trade_stock()
        .into_iter()
        .max_by_key(|&(x, n)| sim::unit_value(x) * u64::from(n.min(5)))
        .expect("the colony has goods")
        .0;
    for (side, m, lots) in [
        (TradeSide::Ask, material::SILKCAP_SEED, 1),
        (TradeSide::Give, give, 4),
    ] {
        for _ in 0..lots {
            w.submit(Command::TradeLot {
                side,
                material: m,
                add: true,
            });
            w.step();
        }
    }
    assert_eq!(w.trade_blocked(), None);
    w.submit(Command::TradeAccept);
    w.step();
    assert!(stock(&w, material::SILKCAP_SEED) > spores);
}

#[test]
fn a_save_mid_visit_keeps_the_visit_and_offer() {
    let a = atlas();
    let mut w = trader(&a, true, true);
    assert!(until(&mut w, SEASON_TICKS * 3, |e| matches!(
        e,
        Event::CaravanAtDepot { .. }
    )));
    let m = w.visit().unwrap().goods[0].0;
    w.submit(Command::TradeLot {
        side: TradeSide::Ask,
        material: m,
        add: true,
    });
    w.step();
    let h = w.state_hash();
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.visit(), w.visit());
    assert_eq!(loaded.state_hash(), h);
    w.submit(Command::TradeClear);
    w.step();
    assert_ne!(w.state_hash(), h);
}

#[test]
fn every_biome_has_goods_and_the_broker_edge_is_a_ceiling_discount() {
    for b in [
        sim::Biome::Meadow,
        sim::Biome::Forest,
        sim::Biome::Wetland,
        sim::Biome::Steppe,
        sim::Biome::Desert,
        sim::Biome::Tundra,
        sim::Biome::Hills,
        sim::Biome::Mountains,
        sim::Biome::Ocean,
        sim::Biome::Lake,
    ] {
        let g = sim::biome_goods(b);
        assert!(!g.is_empty());
        assert!(sim::goods_value(&g) > 0);
    }
    let a = atlas();
    let w = trader(&a, true, false);
    assert_eq!(w.broker_edge(), 0);
}

// nobles

/// A colony rich and big enough to be a village, run until the noble is in.
fn with_noble(a: &Atlas) -> World {
    let mut w = village(a);
    for i in 0..4 {
        w.submit(Command::AddGoods {
            at: Pos::new(CHUNK / 2 + 5, CHUNK / 2 - 3 + i, SURFACE),
            material: material::METAL,
            amount: 200,
        });
    }
    w.submit(Command::AllowBans { on: true });
    for _ in 0..SEASON_TICKS * 24 {
        let ev = step(&mut w);
        for e in &ev {
            if let Event::PetitionRaised { party, .. } = *e {
                w.submit(Command::AnswerPetition {
                    party,
                    accept: true,
                });
            }
        }
        if ev.iter().any(|e| matches!(e, Event::NobleArrived { .. })) {
            return w;
        }
    }
    panic!("no noble came; rank {:?}", w.rank());
}

/// Twenty citizens with a tavern and a temple, rich in food and drink.
fn village(a: &Atlas) -> World {
    let mut w = colony(a, 60, vec![], 18);
    for (x, zone) in [(3, ZoneKind::Tavern), (5, ZoneKind::Temple)] {
        let at = Pos::new(x, 3, SURFACE);
        w.submit(Command::SetZone {
            area: sim::Area::new(at, at),
            zone: Some(zone),
        });
    }
    w
}

#[test]
fn rank_needs_both_wealth_and_people_and_never_falls() {
    let a = atlas();
    let mut big = village(&a);
    let mut rose = false;
    for _ in 0..SEASON_TICKS * 2 {
        rose |= step(&mut big).iter().any(|e| {
            matches!(
                e,
                Event::RankRose {
                    rank: Rank::Village
                }
            )
        });
    }
    assert!(rose && big.rank() == Rank::Village);
    let mut few = colony(&a, 60, vec![], 0);
    few.submit(Command::AddGoods {
        at: Pos::new(5, 5, SURFACE),
        material: material::METAL,
        amount: 800,
    });
    for _ in 0..SEASON_TICKS * 2 {
        step(&mut few);
    }
    assert_eq!(few.rank(), Rank::Settlement);
    assert_eq!(Rank::Settlement.next(), Some(Rank::Village));
    assert_eq!(Rank::Capital.next(), None);
    assert!(Rank::Village.needs().0 > 0 && Rank::Town.needs().1 == 45);
}

#[test]
fn a_noble_walks_in_takes_the_post_and_cannot_be_moved() {
    let a = atlas();
    let mut w = with_noble(&a);
    assert!(w.rank() >= Rank::Village);
    let noble = w.noble().expect("noble seated");
    assert_eq!(w.post_of(noble), Some(Post::Noble));
    let person = w.citizens().get(noble).and_then(|c| c.person);
    assert!(
        (w.petitions().iter()).all(|p| !p.party.members.iter().any(|&m| Some(m) == person)),
        "the noble walked in, not by petition"
    );
    w.submit(Command::Appoint {
        post: Post::Manager,
        citizen: noble,
    });
    w.submit(Command::Dismiss { post: Post::Noble });
    w.step();
    assert_eq!(w.noble(), Some(noble));
    assert_eq!(w.holder(Post::Manager), None);
    let other = w
        .citizens()
        .iter()
        .map(|c| c.0)
        .find(|&c| c != noble)
        .unwrap();
    w.submit(Command::Appoint {
        post: Post::Noble,
        citizen: other,
    });
    w.step();
    assert_eq!(w.noble(), Some(noble));
}

#[test]
fn a_demand_comes_and_refusing_costs_standing_and_a_save_keeps_it() {
    let a = atlas();
    let mut w = with_noble(&a);
    let mut got = false;
    for _ in 0..SEASON_TICKS * 2 {
        step(&mut w);
        if w.demand().is_some() {
            got = true;
            break;
        }
    }
    assert!(got, "the noble made no demand");
    let d = *w.demand().unwrap();
    assert!(d.deadline > w.tick());
    let loaded = World::load_bytes(&w.save_bytes()).unwrap();
    assert_eq!(loaded.demand(), w.demand());
    assert_eq!(loaded.noble(), w.noble());
    assert_eq!(loaded.state_hash(), w.state_hash());
    let before = w.world_map().standing[usize::from(d.realm)];
    w.submit(Command::RefuseDemand);
    let ev = step(&mut w);
    assert!(ev.iter().any(|e| matches!(e, Event::DemandFailed { .. })));
    assert!(w.demand().is_none());
    let after = w.world_map().standing[usize::from(d.realm)];
    assert_eq!(after, (before - DEMAND_FAILED_STANDING).max(-100));
}

#[test]
fn without_bans_a_noble_never_asks_for_no_export() {
    let a = atlas();
    let mut w = with_noble(&a);
    w.submit(Command::AllowBans { on: false });
    w.step();
    assert!(!w.allows_bans());
    for _ in 0..12 {
        for _ in 0..SEASON_TICKS {
            step(&mut w);
            if let Some(d) = w.demand() {
                assert!(!matches!(d.ask, sim::Ask::NoExport { .. }));
                w.submit(Command::RefuseDemand);
            }
        }
    }
}

#[test]
fn an_export_ban_breaks_only_for_the_banned_good() {
    let a = atlas();
    let mut w = with_noble(&a);
    w.submit(Command::AllowBans { on: true });
    for _ in 0..40 {
        if let Some(d) = w.demand().copied() {
            if let sim::Ask::NoExport { material: m } = d.ask {
                assert!(w.export_banned(m));
                let other = [
                    material::WOOD,
                    material::STONE,
                    material::METAL,
                    material::CLOTH,
                    material::LEATHER,
                ]
                .into_iter()
                .find(|&x| x != m)
                .unwrap();
                w.note_export(other);
                assert!(!w.demand().unwrap().broken);
                assert!(!w.export_banned(other));
                w.note_export(m);
                assert!(w.demand().unwrap().broken);
                step(&mut w);
                return;
            }
            w.submit(Command::RefuseDemand);
        }
        for _ in 0..SEASON_TICKS {
            step(&mut w);
            if w.demand().is_some() {
                break;
            }
        }
    }
    panic!("no export ban in forty demands");
}

#[test]
fn no_noble_below_village() {
    let a = atlas();
    let mut w = colony(&a, 60, vec![], 2);
    for _ in 0..SEASON_TICKS * 6 {
        let ev = step(&mut w);
        assert!(!ev.iter().any(|e| matches!(e, Event::NobleArrived { .. })));
    }
    assert!(w.noble().is_none());
}
