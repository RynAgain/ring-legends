use super::super::testkit::{self, Z};
use super::*;
use crate::world::wealth::CUT_PERCENT;
use crate::{Command, Furniture, WealthSource, WorkshopKind, material as m, unit_value};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

fn jeweler(w: &mut World) -> Pos {
    let p = at(10, 5);
    let piece = Furniture::Workshop(WorkshopKind::Jeweler);
    w.furniture.insert(p, piece);
    w.add_workshop(p, piece);
    p
}

fn cut_gems(w: &World) -> Vec<(MaterialId, u16)> {
    let piles = w
        .piles
        .values()
        .filter(|p| m::cut_gem(p.material).is_some());
    piles.map(|p| (p.material, p.amount)).collect()
}

fn until_cut(w: &mut World, n: u16) {
    for _ in 0..6000 {
        if cut_gems(w).iter().map(|c| c.1).sum::<u16>() >= n {
            return;
        }
        w.step();
    }
    panic!("no gem was cut");
}

#[test]
fn rough_gems_are_cut_one_for_one_and_are_worth_more() {
    for gem in m::GEMS {
        let mut w = testkit::hall();
        let bench = jeweler(&mut w);
        testkit::citizen(&mut w, 9, 5);
        w.drop_goods(at(4, 3), gem, 3);
        w.queue_add(bench, 0, 3);
        until_cut(&mut w, 3);
        assert_eq!(w.stock(gem), 0);
        assert_eq!(w.stock(m::CUT_GEM), 3);
        for (cut, n) in cut_gems(&w) {
            assert_eq!(m::cut_gem(cut).map(|c| c.0), Some(gem));
            assert!(unit_value(cut) > unit_value(gem));
            let line = WealthSource::Goods(m::CUT_GEM);
            assert!(w.wealth_sources().iter().any(|l| l.0 == line), "{n}");
        }
    }
}

#[test]
fn an_order_for_one_gem_takes_it_before_a_nearer_one() {
    let mut w = testkit::hall();
    let bench = jeweler(&mut w);
    testkit::citizen(&mut w, 9, 5);
    w.drop_goods(at(8, 5), m::DIAMOND, 2);
    w.drop_goods(at(3, 3), m::GARNET, 1);
    w.queue_add_of(bench, 0, 1, m::GARNET);
    until_cut(&mut w, 1);
    assert_eq!(w.stock(m::DIAMOND), 2);
    assert_eq!(m::cut_gem(cut_gems(&w)[0].0).unwrap().0, m::GARNET);
}

#[test]
fn a_better_cutter_cuts_better_gems() {
    let worth = |level| {
        let mut w = testkit::hall();
        let mut sum = 0;
        for t in 0..400 {
            w.tick = t;
            sum += unit_value(w.cut_gem(at(10, 5), m::RUBY, level));
        }
        sum
    };
    let (raw, old) = (worth(0), worth(20));
    assert!(raw > 400 * unit_value(m::RUBY));
    assert!(old * 100 > raw * 115, "{raw} and {old}");
    assert!(CUT_PERCENT.is_sorted_by(|a, b| a < b));
}

/// Coins double their bar at a tenth of the trouble; a beginner's gem does
/// less than that, a flawless one more.
#[test]
fn a_gem_cut_well_is_worth_less_than_a_bar_struck_to_coins() {
    assert!(CUT_PERCENT[0] < crate::COIN_PERCENT);
    assert!(CUT_PERCENT[2] > crate::COIN_PERCENT);
}

#[test]
fn the_auto_fort_builds_no_jeweler_and_cuts_nothing() {
    use crate::AutoPart;
    use crate::world::autofort::PartCfg;
    let mut w = testkit::hall();
    let bench = jeweler(&mut w);
    for i in 0..5 {
        testkit::citizen(&mut w, 1 + i, 1);
    }
    w.drop_goods(at(14, 3), m::RUBY, 30);
    let cfg = PartCfg::new(AutoPart::Production);
    let plans = crate::world::autoplan_ops::plan_production(&w, &cfg);
    for c in plans.into_iter().flat_map(|p| p.commands) {
        match c {
            Command::KeepSet { at, .. } | Command::QueueAdd { at, .. } => assert_ne!(at, bench),
            _ => {}
        }
    }
}

const KINDS: [ItemKind; 3] = [ItemKind::PlainRing, ItemKind::PlainAmulet, ItemKind::Crown];

fn lay(w: &mut World, kind: ItemKind, metal: MaterialId, p: Pos) -> ItemId {
    w.make_item(p, kind, metal, 0, None)
}

fn worn_kinds(w: &World, cid: CitizenId) -> Vec<ItemKind> {
    let worn = w.jewels_of(cid).iter();
    worn.map(|&i| w.items.get(i).unwrap().kind).collect()
}

#[test]
fn a_jeweler_makes_rings_amulets_and_crowns_without_magic() {
    for (n, r) in WorkshopKind::Jeweler.recipes().iter().enumerate() {
        let crate::Product::Item(kind) = r.product else {
            continue;
        };
        let mut w = testkit::hall();
        let bench = jeweler(&mut w);
        testkit::citizen(&mut w, 9, 5);
        w.drop_goods(at(4, 3), r.input, r.cost);
        w.queue_add(bench, n as u8, 1);
        while w.items.is_empty() {
            w.step();
            assert!(w.tick < 4000, "{kind:?} was not made");
        }
        let (_, made) = w.items.iter().next().unwrap();
        assert_eq!((made.kind, made.material), (kind, r.input));
        assert!(made.magic.is_none() && !kind.is_magic() && kind.is_jewellery());
        assert_eq!(w.stock(r.input), 0);
    }
    assert!(!ItemKind::MagicRing.is_jewellery() && !ItemKind::Amulet.is_jewellery());
}

#[test]
fn plain_jewellery_takes_no_magic_slot_and_gives_no_power() {
    let mut w = testkit::hall();
    let cid = testkit::citizen(&mut w, 3, 3);
    let ring = lay(&mut w, ItemKind::PlainRing, m::GOLD, at(3, 3));
    assert!(!w.can_wear(cid, ring));
    w.submit(Command::WearMagic {
        citizen: cid,
        item: ring,
    });
    w.submit(Command::WearJewel {
        citizen: cid,
        item: ring,
    });
    w.apply_pending();
    assert!(w.citizens.get(cid).unwrap().charms.is_empty());
    assert_eq!(w.jewels_of(cid), [ring]);
    let magic = crate::world::charms::kit::magic_of(crate::TraitEffect::Mood, 2);
    for _ in 0..2 {
        let it = w.lay_magic_for_tests(ItemKind::MagicRing, magic, at(3, 3));
        assert!(w.can_wear(cid, it) && !w.can_wear_jewel(cid, it));
        w.wear_magic(cid, it);
    }
    assert_eq!(w.citizens.get(cid).unwrap().charms.len(), 2);
    assert_eq!(w.charm_power(cid, crate::TraitEffect::Mood), 4);
    w.check_invariants().expect("holds");
}

#[test]
fn people_take_one_piece_a_day_and_the_least_adorned_come_first() {
    let mut w = testkit::hall();
    let (a, b) = (
        testkit::citizen(&mut w, 3, 3),
        testkit::citizen(&mut w, 4, 3),
    );
    for kind in [ItemKind::PlainRing, ItemKind::PlainAmulet] {
        lay(&mut w, kind, m::SILVER, at(6, 3));
    }
    w.hand_out_jewels();
    assert_eq!((w.jewels_of(a).len(), w.jewels_of(b).len()), (1, 1));
    for _ in 0..3 {
        lay(&mut w, ItemKind::PlainRing, m::SILVER, at(6, 3));
        w.hand_out_jewels();
    }
    let ring = |cid| {
        worn_kinds(&w, cid)
            .iter()
            .filter(|k| **k == ItemKind::PlainRing)
            .count()
    };
    assert_eq!((ring(a), ring(b)), (1, 1), "one ring each");
    w.check_invariants().expect("holds");
}

#[test]
fn a_crown_is_for_a_noble_and_what_lies_in_a_vault_stays() {
    let mut w = testkit::hall();
    let common = testkit::citizen(&mut w, 3, 3);
    let crown = lay(&mut w, ItemKind::Crown, m::GOLD, at(6, 3));
    w.hand_out_jewels();
    assert!(w.jewels_of(common).is_empty() && !w.can_wear_jewel(common, crown));
    let noble = testkit::citizen(&mut w, 4, 3);
    w.posts[crate::Post::Noble as usize] = Some(noble);
    assert!(w.may_wear_crown(noble));
    w.hand_out_jewels();
    assert_eq!(w.jewels_of(noble), [crown]);
    let kept = lay(&mut w, ItemKind::PlainRing, m::GOLD, at(8, 3));
    w.submit(Command::SetZone {
        zone: Some(crate::ZoneKind::Vault),
        area: crate::Area::new(at(8, 3), at(8, 3)),
    });
    w.apply_pending();
    assert!(w.in_vault(at(8, 3)));
    w.hand_out_jewels();
    assert!(w.item_at[&at(8, 3)].contains(&kept));
}

#[test]
fn jewellery_lifts_the_mood_and_is_left_where_the_wearer_falls() {
    let mut w = testkit::hall();
    let cid = testkit::citizen(&mut w, 3, 3);
    let other = testkit::citizen(&mut w, 5, 3);
    w.rank = crate::Rank::Village;
    w.posts[crate::Post::Noble as usize] = Some(cid);
    for kind in KINDS {
        let it = lay(&mut w, kind, m::SILVER, at(3, 3));
        w.wear_jewel(cid, it);
    }
    assert_eq!(w.jewel_joy(cid), 3);
    assert_eq!(w.jewel_joy(other), 0);
    for _ in 0..200 {
        w.step();
    }
    let glad = |w: &World, id| {
        let feelings = &w.citizens.get(id).unwrap().feelings;
        feelings
            .thoughts
            .iter()
            .any(|t| matches!(t.kind, crate::ThoughtKind::Adorned(3)))
    };
    assert!(glad(&w, cid) && !glad(&w, other));
    w.kill(cid, crate::Death::OldAge);
    assert!(w.jewels.worn.is_empty());
    let left = w.items.iter().filter(|(_, i)| KINDS.contains(&i.kind));
    assert_eq!(left.count(), 3);
    w.step();
    w.check_invariants().expect("holds");
}

#[test]
fn worn_jewellery_comes_back_from_a_save() {
    let mut w = testkit::hall();
    let cid = testkit::citizen(&mut w, 3, 3);
    let plain = w.state_hash();
    let it = lay(&mut w, ItemKind::PlainRing, m::SYLUVEL, at(3, 3));
    w.wear_jewel(cid, it);
    assert_ne!(w.state_hash(), plain);
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.jewels_of(cid), [it]);
}

#[test]
fn worlds_from_before_jewellery_load_unchanged() {
    let mut w = testkit::hostile_colony(0, 3);
    for _ in 0..20 {
        w.step();
    }
    w.belongings.clear();
    // Older saves have no list of rings.
    w.people.rings.clear();
    let everyone: Vec<_> = w.citizens.iter().map(|(cid, _)| cid).collect();
    for cid in everyone {
        w.citizens.get_mut(cid).expect("there").sets = Default::default();
    }
    for version in 89..=94 {
        let old = World::load_bytes(&w.save_bytes_as(version)).expect("loads");
        assert_eq!(old.state_hash(), w.state_hash(), "version {version}");
        assert!(old.jewels.worn.is_empty());
        assert_eq!(old.save_bytes_as(version), w.save_bytes_as(version));
    }
}

/// Each bar made to jewellery is worth two and a half at the plainest,
/// which coins at two nearly match, and five times that from a master.
#[test]
fn jewellery_is_worth_its_bars_and_the_hand() {
    for metal in [m::SILVER, m::GOLD, m::SYLUVEL] {
        for r in WorkshopKind::Jeweler
            .recipes()
            .iter()
            .filter(|r| r.input == metal)
        {
            let crate::Product::Item(kind) = r.product else {
                continue;
            };
            let bars = u64::from(r.cost) * unit_value(metal);
            let worth = |q| {
                crate::world::wealth::item_value(metal, q) * crate::world::arms::value_percent(kind)
                    / 100
            };
            assert_eq!(worth(Quality::Plain) * 2, bars * 5, "{kind:?}");
            assert_eq!(worth(Quality::Masterwork) * 2, bars * 25, "{kind:?}");
            let magic = crate::world::wealth::item_value(metal, Quality::Plain);
            assert!(worth(Quality::Plain) < magic, "a magic ring is worth more");
        }
    }
}

fn recipe_to_set(kind: ItemKind) -> u8 {
    let recipes = WorkshopKind::Jeweler.recipes();
    let set = recipes
        .iter()
        .position(|r| r.product == crate::Product::Set(kind));
    set.expect("a gem goes in it") as u8
}

#[test]
fn a_gem_is_set_in_each_kind_of_thing_and_adds_its_worth() {
    sets_in_everything(m::cut_of(m::RUBY, 1));
}

#[test]
fn demon_ash_is_set_wherever_a_cut_gem_goes() {
    sets_in_everything(m::ash_of(6));
}

fn sets_in_everything(gem: MaterialId) {
    let recipes = WorkshopKind::Jeweler.recipes();
    let kinds = recipes.iter().filter_map(|r| match r.product {
        crate::Product::Set(kind) => Some(kind),
        _ => None,
    });
    for kind in kinds {
        let mut w = testkit::hall();
        let bench = jeweler(&mut w);
        testkit::citizen(&mut w, 9, 5);
        let it = lay(&mut w, kind, m::SILVER, at(5, 4));
        let plain = w.item_worth(it);
        let before = w.wealth();
        w.drop_goods(at(4, 3), gem, 1);
        w.queue_add(bench, recipe_to_set(kind), 1);
        while w.gem_in(it).is_none() {
            w.step();
            w.check_invariants().expect("holds");
            assert!(w.tick < 4000, "no gem in the {kind:?}");
        }
        assert_eq!(w.gem_in(it), Some(gem));
        assert_eq!(
            w.item_worth(it),
            plain + unit_value(gem) * SET_PERCENT / 100
        );
        // The gem was worth its own price before.
        let more = unit_value(gem) * (SET_PERCENT - 100) / 100;
        assert_eq!(w.wealth(), before + unit_value(gem) + more, "{kind:?}");
        let sources: u64 = w.wealth_sources().iter().map(|s| s.1).sum();
        assert_eq!(sources, w.wealth());
        assert_eq!(w.stock(m::CUT_GEM), 0);
        assert!(
            w.item_at.values().flatten().any(|&i| i == it),
            "it lies free"
        );
    }
}

#[test]
fn a_gem_goes_only_in_a_thing_without_one_and_never_in_magic_or_an_artifact() {
    let mut w = testkit::hall();
    let bench = jeweler(&mut w);
    testkit::citizen(&mut w, 9, 5);
    let chair = lay(&mut w, ItemKind::Chair, m::WOOD, at(5, 4));
    w.jewels.set.insert(chair, m::cut_of(m::RUBY, 0));
    let magic = crate::world::charms::kit::magic_of(crate::TraitEffect::Mood, 2);
    let sword = lay(&mut w, ItemKind::Sword, m::STEEL_BAR, at(6, 4));
    w.items.get_mut(sword).unwrap().magic = Some(magic);
    w.drop_goods(at(4, 3), m::cut_of(m::DIAMOND, 0), 2);
    for kind in [ItemKind::Chair, ItemKind::Sword] {
        let n = recipe_to_set(kind);
        w.queue_add(bench, n, 1);
        assert_eq!(w.line_wait(bench, n), Some(crate::Wait::NoItem(kind)));
    }
    for _ in 0..800 {
        w.step();
    }
    assert_eq!(w.gem_in(chair), Some(m::cut_of(m::RUBY, 0)));
    assert_eq!(w.gem_in(sword), None);
    // One gem is at most brought to the bench, where it waits for a chair.
    let held = u32::from(w.workshops[&bench].held);
    assert_eq!(w.stock(m::CUT_GEM) + held, 2);
    let other = lay(&mut w, ItemKind::Chair, m::WOOD, at(5, 5));
    for _ in 0..2000 {
        w.step();
    }
    assert!(w.gem_in(other).is_some());
}

#[test]
fn a_line_can_name_an_ash_and_the_bench_can_leave_it_alone() {
    let set_in = |named: MaterialId, off: bool| {
        let mut w = testkit::hall();
        let bench = jeweler(&mut w);
        testkit::citizen(&mut w, 9, 5);
        let ring = lay(&mut w, ItemKind::PlainRing, m::GOLD, at(5, 4));
        // The ash lies nearest.
        w.drop_goods(at(8, 5), m::ash_of(7), 1);
        w.drop_goods(at(3, 3), m::cut_of(m::RUBY, 0), 1);
        w.drop_goods(at(3, 5), m::ash_of(2), 1);
        if off {
            w.workshops.get_mut(&bench).unwrap().refused = (0..m::ASHES).map(m::ash_of).collect();
        }
        w.queue_add_of(bench, recipe_to_set(ItemKind::PlainRing), 1, named);
        for _ in 0..2000 {
            w.step();
        }
        w.gem_in(ring)
    };
    assert_eq!(set_in(m::ash_of(2), false), Some(m::ash_of(2)));
    assert_eq!(set_in(0, true), Some(m::cut_of(m::RUBY, 0)));
}

#[test]
fn a_keep_of_gem_set_chairs_is_met_by_them_alone() {
    let mut w = testkit::hall();
    let bench = jeweler(&mut w);
    testkit::citizen(&mut w, 9, 5);
    for x in 3..7 {
        lay(&mut w, ItemKind::Chair, m::WOOD, at(x, 4));
    }
    w.drop_goods(at(4, 3), m::cut_of(m::GARNET, 0), 4);
    w.keep_set(bench, recipe_to_set(ItemKind::Chair), 2);
    for _ in 0..3000 {
        w.step();
    }
    assert_eq!(w.jewels.set.len(), 2);
    assert_eq!(w.stock(m::CUT_GEM), 2);
}

#[test]
fn a_gem_stays_in_a_sword_taken_up_and_put_down() {
    let mut w = testkit::hostile_colony(0, 3);
    let cid = w
        .citizens
        .iter()
        .find(|(_, c)| c.person.is_some())
        .unwrap()
        .0;
    let p = w.citizens.get(cid).unwrap().pos;
    let sword = lay(&mut w, ItemKind::Sword, m::STEEL_BAR, p);
    let gem = m::cut_of(m::SAPPHIRE, 2);
    w.jewels.set.insert(sword, gem);
    w.citizens.get_mut(cid).unwrap().arms.duty =
        Some(crate::world::squads::Duty::Fetch { item: sword, at: p });
    w.work_duty(cid);
    assert!(!w.items.contains(sword));
    assert_eq!(w.gem_in_gear(cid, ItemKind::Sword), Some(gem));
    assert!(w.jewels.set.is_empty());
    w.prune_gems();
    w.shed(cid, |_| false);
    assert_eq!(w.gem_in_gear(cid, ItemKind::Sword), None);
    let (&item, &kept) = w.jewels.set.iter().next().expect("in the sword again");
    assert_eq!(
        (w.items.get(item).unwrap().kind, kept),
        (ItemKind::Sword, gem)
    );
    w.items.remove(item);
    w.prune_gems();
    assert!(w.jewels.set.is_empty());
}

#[test]
fn a_gem_in_furniture_makes_the_room_finer_and_in_a_ring_the_wearer_gladder() {
    let mut w = testkit::hall();
    let gem = m::cut_of(m::RUBY, 0);
    let chair = lay(&mut w, ItemKind::Chair, m::WOOD, at(5, 4));
    w.lift_item(chair);
    w.furniture.insert(at(5, 4), Furniture::Chair);
    w.placed.insert(at(5, 4), chair);
    w.submit(Command::SetZone {
        zone: Some(crate::ZoneKind::Tavern),
        area: crate::Area::new(at(4, 3), at(7, 6)),
    });
    w.apply_pending();
    let value = |w: &World| w.room_value(w.zones.iter().next().unwrap().1);
    let bare = value(&w);
    w.jewels.set.insert(chair, gem);
    assert_eq!(value(&w), bare + ROOM_GEM);
    assert_eq!(w.gem_at(at(5, 4)), Some(gem));
    let cid = testkit::citizen(&mut w, 3, 3);
    let ring = lay(&mut w, ItemKind::PlainRing, m::GOLD, at(3, 3));
    w.wear_jewel(cid, ring);
    assert_eq!(w.jewel_joy(cid), 1);
    w.jewels.set.insert(ring, gem);
    assert_eq!(w.jewel_joy(cid), 2);
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(back.gem_in(ring), Some(gem));
}

#[test]
fn a_gem_in_a_statue_counts_in_its_room_and_changes_nothing_it_shows() {
    use crate::{Folk, Likeness, Pose};
    let mut w = testkit::hall();
    let shows = Likeness::Person(Folk::Elf, Pose::Leading);
    w.put_statue_for_tests(at(5, 4), m::MARBLE, shows, 5);
    w.submit(Command::SetZone {
        zone: Some(crate::ZoneKind::Tavern),
        area: crate::Area::new(at(4, 3), at(7, 6)),
    });
    w.apply_pending();
    let value = |w: &World| w.room_value(w.zones.iter().next().unwrap().1);
    let (bare, statue) = (value(&w), w.placed[&at(5, 4)]);
    let line = w.statue(statue).unwrap().line.clone();
    w.jewels.set.insert(statue, m::cut_of(m::RUBY, 0));
    assert_eq!(value(&w), bare + ROOM_GEM);
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.statue(statue).unwrap().line, line);
    assert_eq!(back.gem_at(at(5, 4)), Some(m::cut_of(m::RUBY, 0)));
}

#[test]
fn a_box_in_a_store_takes_jewellery_and_loose_gems() {
    use crate::StoreBin;
    for kind in [ItemKind::PlainRing, ItemKind::PlainAmulet, ItemKind::Crown] {
        assert_eq!(StoreBin::for_item(kind), Some(StoreBin::Box), "{kind:?}");
    }
    let cut = material::cut_of(material::RUBY, 1);
    for gem in [material::RUBY, cut] {
        assert_eq!(StoreBin::for_goods(gem), StoreBin::Box);
    }
}
