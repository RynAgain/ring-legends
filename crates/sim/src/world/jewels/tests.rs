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
