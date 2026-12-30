use sim::{
    Area, Attribute, Command, DIG_TICKS, DigKind, DigOrder, Folk, Labors, MAX_LEVEL, Map, Mind,
    PersonId, Pos, Register, Rng, Shape, Skills, World, shift_roll, slowness, trade, work_ticks,
};

const Z: i32 = 10;

fn surface() -> World {
    let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
    w.set_migration(false);
    w.set_people(Register::lineage(4, 6));
    w
}

fn total_levels(s: &Skills) -> u32 {
    sim::LABORS.iter().map(|&l| u32::from(s.level(l))).sum()
}

/// A living person of `age` or more whose years gave them `level` or
/// more at mining.
fn miner(w: &World, age: i32, level: u8) -> PersonId {
    let r = w.people();
    r.living()
        .into_iter()
        .find(|&id| {
            let p = r.get(id);
            (age..p.folk.old_age()).contains(&p.age(r.year))
                && Mind::of(r, id).speed(Attribute::Strength) == 100
                && Skills::from_years(r.seed, id, p.skill_years(r.year)).level(Labors::MINING)
                    >= level
        })
        .expect("a skilled miner among the living")
}

/// A world with one citizen beside (4, 4), who is `person` if given.
fn with_digger(person: Option<PersonId>) -> World {
    let mut w = surface();
    let at = Pos::new(4, 3, Z);
    match person {
        Some(person) => w.submit(Command::SpawnPerson { at, person }),
        None => w.submit(Command::SpawnCitizen { at }),
    }
    for kind in [sim::ItemKind::Pick, sim::ItemKind::Axe] {
        w.submit(Command::AddItem {
            at,
            kind,
            material: sim::material::STONE,
        });
    }
    w.apply_pending();
    w
}

/// Ticks from the order until the floor at (4, 4) is channeled open.
fn ticks_to_dig(w: &mut World) -> u64 {
    let at = Pos::new(4, 4, Z);
    w.submit(Command::Designate {
        area: Area::single(at),
        order: DigOrder::new(DigKind::Channel),
    });
    for t in 1..400 {
        w.step();
        if w.map().get(at).unwrap().shape() != Shape::Floor {
            return t;
        }
    }
    panic!("never dug");
}

fn men(age: i32) -> Option<(Folk, i32)> {
    Some((Folk::Men, age))
}

#[test]
fn work_gets_quicker_with_level_and_slower_for_elders() {
    assert_eq!(work_ticks(20, 0, men(30)), 20);
    assert_eq!(work_ticks(20, 0, None), 20);
    assert_eq!(work_ticks(20, 10, men(30)), 16);
    assert_eq!(work_ticks(20, MAX_LEVEL, men(30)), 13);
    assert_eq!(work_ticks(20, 0, men(70)), 25);
    assert_eq!(work_ticks(20, 0, men(75)), 27);
    assert_eq!(work_ticks(20, 0, men(120)), 32);
    assert_eq!(work_ticks(1, MAX_LEVEL, men(30)), 1);
    let mut last = u32::MAX;
    for level in 0..=MAX_LEVEL {
        let t = work_ticks(50, level, men(40));
        assert!(t <= last);
        last = t;
    }
}

#[test]
fn practice_levels_up_at_a_rising_cost_and_stops_at_the_top() {
    let mut s = Skills::default();
    for (level, cost) in [3, 13, 30, 53, 83].into_iter().enumerate() {
        for _ in 1..cost {
            s.practice(Labors::FARMING);
        }
        assert_eq!(s.level(Labors::FARMING), level as u8);
        s.practice(Labors::FARMING);
        assert_eq!(s.level(Labors::FARMING), level as u8 + 1);
    }
    assert_eq!(s.level(Labors::MINING), 0);
    for _ in 0..60_000 {
        s.practice(Labors::FARMING);
    }
    assert_eq!(s.level(Labors::FARMING), MAX_LEVEL);
}

#[test]
fn years_give_skills_from_age_spread_over_a_few_labors() {
    let ages = [8, 14, 18, 30, 50, 69, 90];
    let mut last = 0;
    for age in ages {
        let s = Skills::from_years(5, 7, age);
        let total = total_levels(&s);
        assert!(total >= last, "more years, more skill");
        assert_eq!(total, ((age - 10) / 2).max(0) as u32, "age {age}");
        let used = sim::LABORS.iter().filter(|&&l| s.level(l) > 0).count();
        assert!(used <= 3);
        assert!(sim::LABORS.iter().all(|&l| s.level(l) <= MAX_LEVEL));
        last = total;
    }
    let mut split: Vec<u8> = sim::LABORS
        .iter()
        .map(|&l| Skills::from_years(5, 7, 40).level(l))
        .filter(|&n| n > 0)
        .collect();
    split.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(split, vec![7, 4, 4], "half, 30 percent, the rest");
    assert_eq!(Skills::from_years(5, 7, 40), Skills::from_years(5, 7, 40));
    let differ = (0..30).any(|p| Skills::from_years(5, p, 40) != Skills::from_years(5, 0, 40));
    assert!(differ, "people differ");
    assert_ne!(Skills::from_years(5, 7, 40), Skills::from_years(6, 7, 40));
}

#[test]
fn citizens_from_the_register_start_with_their_years_and_others_with_none() {
    let mut w = surface();
    let id = miner(&w, 30, 3);
    let years = w.people().get(id).skill_years(w.people().year);
    let expect = Skills::from_years(w.people().seed, id, years);
    w.submit(Command::SpawnPerson {
        at: Pos::new(2, 2, Z),
        person: id,
    });
    w.submit(Command::SpawnCitizen {
        at: Pos::new(3, 2, Z),
    });
    w.apply_pending();
    let mut found = 0;
    for (_, c) in w.citizens().iter() {
        if c.person.is_some() {
            assert_eq!(c.skills, expect);
            found += 1;
        } else {
            assert_eq!(c.skills, Skills::default());
        }
    }
    assert_eq!(found, 1);
}

#[test]
fn a_skilled_miner_digs_sooner_by_the_work_ticks_and_practice_teaches() {
    let id = miner(&surface(), 30, 8);
    let r = surface();
    let person = r.people().get(id);
    let (folk, age) = (person.folk, person.age(r.people().year));
    let years = person.skill_years(r.people().year);
    let level = Skills::from_years(r.people().seed, id, years).level(Labors::MINING);
    let mut plain = with_digger(None);
    let mut skilled = with_digger(Some(id));
    let slow = ticks_to_dig(&mut plain);
    let fast = ticks_to_dig(&mut skilled);
    let saved = u64::from(DIG_TICKS - work_ticks(DIG_TICKS, level, Some((folk, age))));
    assert!(saved > 0);
    // The novice reaches Miner 2 on the 16th point, so it digs a tick under
    // the full time.
    assert_eq!(slow - fast, saved - 1);
    let learned = |w: &World| w.citizens().iter().next().unwrap().1.skills;
    let mined = |w: &World| learned(w).level(Labors::MINING);
    assert_eq!(mined(&plain), 2);
    let mut by_hand = Skills::default();
    for _ in 0..DIG_TICKS - 1 {
        by_hand.practice(Labors::MINING);
    }
    assert_eq!(learned(&plain), by_hand);
    assert_eq!(mined(&skilled), level);
}

#[test]
fn many_digs_raise_the_level() {
    let mut w = with_digger(None);
    for x in 5..15 {
        w.submit(Command::Designate {
            area: Area::single(Pos::new(x, 3, Z)),
            order: DigOrder::new(DigKind::Channel),
        });
    }
    for _ in 0..3_000 {
        w.step();
    }
    let c = w.citizens().iter().next().unwrap().1;
    assert_eq!(
        c.skills.level(Labors::MINING),
        5,
        "200 points buy 3, 13, 30, 53 and 83"
    );
    assert_eq!(c.skills.level(Labors::FARMING), 0);
}

#[test]
fn crafting_skill_lifts_quality_and_never_past_the_top_roll() {
    assert_eq!(shift_roll(40, 0), 40);
    assert_eq!(shift_roll(40, 10), 50);
    assert_eq!(shift_roll(90, MAX_LEVEL), 99);
    assert_eq!(
        sim::Quality::from_roll(shift_roll(49, 1)),
        sim::Quality::Good
    );
}

#[test]
fn elders_slow_by_age_and_trades_have_names() {
    assert_eq!(slowness(Folk::Men, 69), 100);
    assert_eq!(slowness(Folk::Men, 70), 125);
    assert_eq!(slowness(Folk::Men, 80), 145);
    assert_eq!(slowness(Folk::Men, 110), 160);
    assert_eq!(trade(Labors::MINING), "Miner");
    assert_eq!(trade(Labors::FARMING), "Farmer");
    let mut s = Skills::default();
    assert!(s.best(3).is_empty());
    for _ in 0..3 {
        s.practice(Labors::FARMING);
    }
    for _ in 0..16 {
        s.practice(Labors::MINING);
    }
    assert_eq!(s.best(3), vec![(Labors::MINING, 2), (Labors::FARMING, 1)]);
}

#[test]
fn skills_survive_a_save_and_load() {
    let id = miner(&surface(), 30, 3);
    let mut w = with_digger(Some(id));
    ticks_to_dig(&mut w);
    let before = w.state_hash();
    let bytes = w.save_bytes();
    let back = World::load_bytes(&bytes).unwrap();
    assert_eq!(back.state_hash(), before);
    let skills = |w: &World| w.citizens().iter().next().unwrap().1.skills;
    assert_eq!(skills(&back), skills(&w));
}

/// A living person whose years gave them crafting level 12 or more.
fn crafter(w: &World) -> PersonId {
    let r = w.people();
    r.living()
        .into_iter()
        .find(|&id| {
            let years = r.get(id).skill_years(r.year);
            // not one near the end of life: an elder may die of age before
            // the queue of 100 is done
            r.get(id).age(r.year) < 60
                && Skills::from_years(r.seed, id, years).level(Labors::CRAFTING) >= 12
        })
        .expect("a crafter among the living")
}

/// The total quality of 100 chairs made by one maker at `shop`, plain if
/// `person` is none.
fn chair_quality(person: Option<PersonId>, shop: Pos) -> usize {
    let mut w = with_digger(person);
    w.step();
    let boss = w.citizens().iter().next().expect("a citizen").0;
    w.submit(Command::Appoint {
        post: sim::Post::Manager,
        citizen: boss,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(1, 1, Z),
        material: sim::material::WOOD,
        amount: 130,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(1, 2, Z),
        material: sim::material::FOOD,
        amount: 200,
    });
    w.submit(Command::AddGoods {
        at: Pos::new(2, 1, Z),
        material: sim::material::DRINK,
        amount: 200,
    });
    w.submit(Command::PlaceFurniture {
        area: Area::single(shop),
        furniture: sim::Furniture::Workshop(sim::WorkshopKind::Carpenter),
    });
    w.submit(Command::QueueAdd {
        at: shop,
        recipe: 0,
        count: 100,
    });
    let mut total = 0;
    let mut made = 0;
    for _ in 0..60_000 {
        w.step();
        for e in w.events() {
            if let sim::Event::ItemMade { quality, .. } = e {
                total += *quality as usize;
                made += 1;
            }
        }
        if made == 100 {
            break;
        }
    }
    assert_eq!(made, 100);
    total
}

#[test]
fn a_skilled_crafter_makes_better_things() {
    let id = crafter(&surface());
    // Quality is rolled from the tick and the bench, so one bench's 100
    // chairs swing with any change to when work finishes; four benches
    // average that out. The plain maker learns fast enough to close part of
    // the gap within its hundred.
    let shops = [(8, 8), (9, 8), (8, 9), (9, 9)].map(|(x, y)| Pos::new(x, y, Z));
    let plain: usize = shops.iter().map(|&s| chair_quality(None, s)).sum();
    let skilled: usize = shops.iter().map(|&s| chair_quality(Some(id), s)).sum();
    assert!(skilled > plain + 20, "{skilled} vs {plain}");
}

#[test]
fn skills_are_part_of_the_world_state() {
    let base = surface();
    let person = miner(&base, 40, 1);
    let hash_with = |seed: u64| {
        let mut w = World::new(Map::layered(1, 1, 1, Z, &mut Rng::new(1)));
        w.set_migration(false);
        let mut people = base.people().clone();
        people.seed = seed;
        w.set_people(people);
        w.submit(Command::SpawnPerson {
            at: Pos::new(4, 3, Z),
            person,
        });
        w.apply_pending();
        let (_, c) = w.citizens().iter().next().unwrap();
        (c.skills, w.state_hash())
    };
    let (a, ha) = hash_with(base.people().seed);
    let (b, hb) = (1..50)
        .map(|s| hash_with(base.people().seed ^ s))
        .find(|(s, _)| *s != a)
        .expect("another seed gives other skills");
    assert_ne!(a, b);
    assert_ne!(ha, hb);
}
