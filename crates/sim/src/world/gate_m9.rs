//! M9 gate checks: aptitude and schools, spells, charge and strain, magic
//! items, The One and its decline, curses, keepers, artifacts, tools and
//! the ring in the world. The ones that only need the public interface
//! are in `tests/gate_m9.rs`.

use super::fight::tests::scene;
use super::leycharge::{Charge, MAX_STRAIN};
use super::testkit::{Z, hall};
use super::{CitizenId, ItemKind, ThoughtKind, World};
use crate::arcane::{CastBlock, DEEPSTONE, EMBERS, ROT, SchoolId, SpellId, WARDINGS};
use crate::{Command, Labors, Plant, PlantKind, Pos, Register, has_aptitude};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A hall whose person 0 has aptitude (or has not, by `gifted`).
fn hall_for(gifted: bool) -> World {
    let mut w = hall();
    w.people = Register::lineage(7, 1);
    w.people.seed = (0..)
        .find(|&s| has_aptitude(s, 0) == gifted)
        .expect("a seed");
    w
}

fn train(w: &mut World, cid: CitizenId, labor: Labors, level: u8) {
    let c = w.citizens.get_mut(cid).expect("live");
    while c.skills.level(labor) < level {
        c.skills.practice(labor);
    }
}

fn arcane_to(w: &mut World, cid: CitizenId, level: u8) {
    let gift = w.has_aptitude(cid);
    let c = w.citizens.get_mut(cid).expect("live");
    while c.skills.arcane() < level {
        c.skills.practice_arcane(gift);
    }
}

fn foundation(w: &mut World, cid: CitizenId, school: SchoolId) {
    let labor = school.def().foundations[0];
    train(w, cid, labor, school.def().level);
}

/// A gifted citizen at 5,5 ready to cast any spell of `school`.
fn caster(w: &mut World, school: SchoolId) -> CitizenId {
    let cid = w.add_citizen(at(5, 5), Some(0));
    foundation(w, cid, school);
    arcane_to(w, cid, 1);
    for n in 0..5 {
        w.learn_spell(cid, SpellId::of(school, n));
    }
    w.charge = Charge {
        now: 10,
        size: 10,
        corruption: 0,
        warded_today: false,
    };
    cid
}

fn cast(w: &mut World, cid: CitizenId, spell: SpellId) {
    w.submit(Command::Cast {
        citizen: cid,
        spell,
    });
    w.apply_pending();
}

fn has_thought(w: &World, cid: CitizenId, kind: ThoughtKind) -> bool {
    w.citizens
        .get(cid)
        .expect("live")
        .feelings
        .thoughts
        .iter()
        .any(|t| t.kind == kind)
}

fn strain(w: &World, cid: CitizenId) -> u8 {
    w.citizens.get(cid).expect("live").strain.level
}

fn set_strain(w: &mut World, cid: CitizenId, level: u8) {
    w.citizens.get_mut(cid).expect("live").strain.level = level;
}

// ---- aptitude and spells -------------------------------------------------

#[test]
fn a_cast_spends_charge_and_strain_and_studies() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    let spell = SpellId::of(EMBERS, 3);
    let def = spell.def();
    cast(&mut w, cid, spell);
    assert_eq!(w.charge.now, 10 - def.charge);
    assert_eq!(strain(&w, cid), def.strain);
    assert!(w.citizens.get(cid).unwrap().strain.cast_today);
    assert!(w.citizens.get(cid).unwrap().skills.hash_word() != 0);
}

#[test]
fn a_cast_adds_twelve_points_of_arcane_study() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    let before = w.citizens.get(cid).unwrap().skills;
    cast(&mut w, cid, SpellId::of(EMBERS, 0));
    let after = w.citizens.get(cid).unwrap().skills;
    let mut by_hand = before;
    for _ in 0..12 {
        by_hand.practice_arcane(true);
    }
    assert_eq!(after.hash_word(), by_hand.hash_word());
}

#[test]
fn every_block_stops_a_cast_and_changes_nothing() {
    let spell = SpellId::of(EMBERS, 0);
    let blocked = |w: &mut World, cid: CitizenId, want: CastBlock| {
        assert!(w.spell_blocks(cid, spell).contains(&want), "{want:?}");
        let (hash, charge) = (w.state_hash(), w.charge);
        cast(w, cid, spell);
        assert_eq!(w.state_hash(), hash, "{want:?} changed the world");
        assert_eq!(w.charge, charge);
    };
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    assert!(w.spell_blocks(cid, spell).is_empty());
    w.citizens.get_mut(cid).unwrap().spells = Default::default();
    blocked(&mut w, cid, CastBlock::NotLearned);
    w.learn_spell(cid, spell);
    w.charge.now = 0;
    blocked(&mut w, cid, CastBlock::NoCharge);
    w.charge.now = 5;
    set_strain(&mut w, cid, MAX_STRAIN);
    blocked(&mut w, cid, CastBlock::TooStrained);
    set_strain(&mut w, cid, 0);
    w.citizens.get_mut(cid).unwrap().skills = Default::default();
    blocked(&mut w, cid, CastBlock::NoArcaneSkill);
    arcane_to(&mut w, cid, 1);
    blocked(
        &mut w,
        cid,
        CastBlock::Foundation {
            best: Labors::SMITHING,
            have: 0,
            need: 8,
        },
    );
}

#[test]
fn a_person_without_aptitude_cannot_cast_or_learn() {
    let mut w = hall_for(false);
    let cid = w.add_citizen(at(5, 5), Some(0));
    foundation(&mut w, cid, EMBERS);
    w.charge.now = 10;
    assert!(!w.has_aptitude(cid));
    assert_eq!(w.citizens.get(cid).unwrap().skills.arcane(), 0);
    w.learn_spell(cid, SpellId::of(EMBERS, 0));
    assert!(
        !w.citizens
            .get(cid)
            .unwrap()
            .spells
            .knows(SpellId::of(EMBERS, 0))
    );
    assert!(
        w.spell_blocks(cid, SpellId::of(EMBERS, 0))
            .contains(&CastBlock::NoAptitude)
    );
}

#[test]
fn a_two_charge_spell_needs_two_left_and_a_one_charge_spell_one() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    w.charge.now = 1;
    let two = SpellId::of(EMBERS, 3);
    let one = SpellId::of(EMBERS, 0);
    assert_eq!(two.def().charge, 2);
    assert!(w.spell_blocks(cid, two).contains(&CastBlock::NoCharge));
    assert!(w.spell_blocks(cid, one).is_empty());
    cast(&mut w, cid, one);
    assert_eq!(w.charge.now, 0);
}

#[test]
fn warm_and_ward_cheer_only_citizens_in_range() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    let near = w.add_citizen(at(8, 5), None);
    let far = w.add_citizen(at(20, 5), None);
    cast(&mut w, cid, SpellId::of(EMBERS, 0));
    assert!(has_thought(&w, near, ThoughtKind::Warmed));
    assert!(!has_thought(&w, far, ThoughtKind::Warmed));
    let ward = w.add_citizen(at(5, 6), None);
    let mut w2 = hall_for(true);
    let c2 = caster(&mut w2, WARDINGS);
    let n2 = w2.add_citizen(at(10, 5), None);
    let f2 = w2.add_citizen(at(30, 5), None);
    cast(&mut w2, c2, SpellId::of(WARDINGS, 2));
    assert!(has_thought(&w2, n2, ThoughtKind::Warded));
    assert!(!has_thought(&w2, f2, ThoughtKind::Warded));
    assert!(!has_thought(&w, ward, ThoughtKind::Warded));
}

#[test]
fn bind_stops_bleeding_and_marks_the_wound_treated() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    let hurt = w.add_citizen(at(6, 5), None);
    w.citizens
        .get_mut(hurt)
        .unwrap()
        .body
        .hurt_part(crate::BodyPart::Arm, crate::Wound::Cut, 3);
    assert!(w.citizens.get(hurt).unwrap().body.is_bleeding());
    cast(&mut w, cid, SpellId::of(EMBERS, 1));
    let body = &w.citizens.get(hurt).unwrap().body;
    assert!(!body.is_bleeding());
    assert!(body.injuries().iter().all(|i| i.treated));
}

#[test]
fn mend_that_breaks_only_eases_broken_bones() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, DEEPSTONE);
    let hurt = w.add_citizen(at(6, 5), None);
    let body = &mut w.citizens.get_mut(hurt).unwrap().body;
    body.hurt_part(crate::BodyPart::Leg, crate::Wound::Break, 2);
    body.hurt_part(crate::BodyPart::Arm, crate::Wound::Cut, 2);
    let sev = |w: &World, wound| {
        w.citizens
            .get(hurt)
            .unwrap()
            .body
            .injuries()
            .iter()
            .find(|i| i.wound == wound)
            .map(|i| i.severity)
    };
    let (cut, brk) = (sev(&w, crate::Wound::Cut), sev(&w, crate::Wound::Break));
    cast(&mut w, cid, SpellId::of(DEEPSTONE, 1));
    assert_eq!(sev(&w, crate::Wound::Cut), cut);
    assert!(sev(&w, crate::Wound::Break) < brk || sev(&w, crate::Wound::Break).is_none());
}

#[test]
fn practice_spells_raise_their_labor() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    let before = w.citizens.get(cid).unwrap().skills.level(Labors::SMITHING);
    let xp = w.citizens.get(cid).unwrap().skills;
    cast(&mut w, cid, SpellId::of(EMBERS, 2));
    let after = w.citizens.get(cid).unwrap().skills;
    assert_ne!(after.hash_word(), xp.hash_word());
    assert!(after.level(Labors::SMITHING) >= before);
}

#[test]
fn delve_orders_the_walls_around_the_caster_dug() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, DEEPSTONE);
    assert_eq!(w.open_jobs(), 0);
    w.map.set(
        at(6, 5),
        crate::Tile::new(crate::material::STONE, crate::Shape::Wall),
    );
    cast(&mut w, cid, SpellId::of(DEEPSTONE, 0));
    assert!(w.open_jobs() > 0, "a wall beside the caster is ordered dug");
}

#[test]
fn quench_puts_out_fires_in_range_only() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    w.fires.left.insert(at(7, 5), 5);
    w.fires.left.insert(at(30, 10), 5);
    cast(&mut w, cid, SpellId::of(EMBERS, 3));
    assert!(!w.fires.left.contains_key(&at(7, 5)));
    assert!(w.fires.left.contains_key(&at(30, 10)));
}

#[test]
fn wither_kills_plants_in_range_and_rot_taints_the_land() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, ROT);
    for p in [at(6, 5), at(30, 10)] {
        w.plants.insert(
            p,
            Plant {
                kind: PlantKind::Shrub,
                age: 0,
                rest: 0,
                ripe: false,
                picker: None,
            },
        );
    }
    cast(&mut w, cid, SpellId::of(ROT, 0));
    assert!(!w.plants.contains_key(&at(6, 5)));
    assert!(w.plants.contains_key(&at(30, 10)));
    assert_eq!(w.charge.corruption, 1);
    assert_eq!(w.citizens.get(cid).unwrap().corruption, 1);
}

#[test]
fn cleanse_lowers_the_land_s_corruption() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, WARDINGS);
    w.charge.corruption = 20;
    cast(&mut w, cid, SpellId::of(WARDINGS, 3));
    assert_eq!(w.charge.corruption, 15);
    assert!(w.charge.warded_today);
}

#[test]
fn ease_lowers_others_strain_and_not_the_casters() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, WARDINGS);
    let other = w.add_citizen(at(6, 5), None);
    set_strain(&mut w, other, 20);
    cast(&mut w, cid, SpellId::of(WARDINGS, 4));
    assert_eq!(strain(&w, other), 15);
    assert_eq!(strain(&w, cid), SpellId::of(WARDINGS, 4).def().strain);
}

#[test]
fn smite_hurts_raiders_in_range() {
    let mut w = scene(3, 2);
    let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
    let raiders: Vec<_> = w.raiders.iter().map(|(id, r)| (id, r.pos)).collect();
    assert!(!raiders.is_empty());
    let pos = raiders[0].1;
    w.citizens.get_mut(cid).unwrap().pos = pos;
    let before: Vec<_> = w
        .raiders
        .iter()
        .map(|(id, r)| (id, r.body.harm()))
        .collect();
    w.people = Register::lineage(7, 1);
    w.people.seed = (0..).find(|&s| has_aptitude(s, 0)).unwrap();
    w.citizens.get_mut(cid).unwrap().person = Some(0);
    foundation(&mut w, cid, EMBERS);
    arcane_to(&mut w, cid, 1);
    w.learn_spell(cid, SpellId::of(EMBERS, 4));
    w.charge = Charge {
        now: 10,
        size: 10,
        corruption: 0,
        warded_today: false,
    };
    cast(&mut w, cid, SpellId::of(EMBERS, 4));
    let after: Vec<_> = w
        .raiders
        .iter()
        .map(|(id, r)| (id, r.body.harm()))
        .collect();
    assert!(
        after.iter().zip(&before).any(|(a, b)| a.1 > b.1) || after.len() < before.len(),
        "a raider beside the caster is hurt"
    );
}

#[test]
fn raise_needs_a_grave_in_reach() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, ROT);
    let raise = SpellId::of(ROT, 2);
    assert!(w.spell_blocks(cid, raise).contains(&CastBlock::NoGrave));
    let hash = w.state_hash();
    cast(&mut w, cid, raise);
    assert_eq!(w.state_hash(), hash);
}

#[test]
fn every_spell_has_a_school_a_cost_and_five_per_school() {
    assert_eq!(SpellId::all().count(), 20);
    for school in SchoolId::ALL {
        let of: Vec<_> = (0..5).map(|n| SpellId::of(school, n)).collect();
        assert!(of.iter().all(|s| s.school() == school));
        assert!(of.iter().all(|s| s.def().charge >= 1 && s.def().strain > 0));
    }
}

// ---- teaching and learning ----------------------------------------------

fn gifted_pair(w: &mut World, gap: i32) -> (CitizenId, CitizenId) {
    let teacher = w.add_citizen(at(5, 5), Some(0));
    let pupil = w.add_citizen(at(5 + gap, 5), Some(0));
    for id in [teacher, pupil] {
        w.citizens.get_mut(id).unwrap().spells = Default::default();
    }
    w.learn_spell(teacher, SpellId::of(EMBERS, 0));
    (teacher, pupil)
}

#[test]
fn an_idle_gifted_teacher_within_three_tiles_teaches() {
    let mut w = hall_for(true);
    let (_, pupil) = gifted_pair(&mut w, 3);
    w.run_teaching();
    let p = w.citizens.get(pupil).unwrap();
    assert!(p.spells.knows(SpellId::of(EMBERS, 0)));
    assert!(p.skills.arcane() >= 1, "learning sets arcane to 1");
}

#[test]
fn teaching_needs_reach_and_a_taught_spell() {
    let mut w = hall_for(true);
    let (_, pupil) = gifted_pair(&mut w, 4);
    w.run_teaching();
    assert!(w.citizens.get(pupil).unwrap().spells.list().is_empty());
    let mut w = hall_for(true);
    let (teacher, pupil) = gifted_pair(&mut w, 2);
    w.run_teaching();
    let known = w.citizens.get(teacher).unwrap().spells;
    for s in w.citizens.get(pupil).unwrap().spells.list() {
        assert!(known.knows(s), "only what the teacher knows");
    }
}

#[test]
fn a_non_gifted_pupil_learns_nothing() {
    let mut w = hall_for(false);
    let teacher = w.add_citizen(at(5, 5), Some(0));
    let pupil = w.add_citizen(at(6, 5), None);
    w.citizens
        .get_mut(teacher)
        .unwrap()
        .spells
        .learn(SpellId::of(EMBERS, 0));
    w.run_teaching();
    assert!(w.citizens.get(pupil).unwrap().spells.list().is_empty());
}

#[test]
fn a_gifted_arrival_knows_exactly_one_spell_and_always_the_same() {
    let mut a = hall_for(true);
    let mut b = hall_for(true);
    let ca = a.add_citizen(at(5, 5), Some(0));
    let cb = b.add_citizen(at(5, 5), Some(0));
    a.teach_gifted(ca);
    b.teach_gifted(cb);
    assert_eq!(a.citizens.get(ca).unwrap().spells.list().len(), 1);
    assert_eq!(
        a.citizens.get(ca).unwrap().spells,
        b.citizens.get(cb).unwrap().spells
    );
    let mut n = hall_for(false);
    let cn = n.add_citizen(at(5, 5), Some(0));
    n.teach_gifted(cn);
    assert!(n.citizens.get(cn).unwrap().spells.list().is_empty());
}

#[test]
fn learning_a_spell_changes_the_state_hash() {
    let mut w = hall_for(true);
    let cid = w.add_citizen(at(5, 5), Some(0));
    let before = w.state_hash();
    w.learn_spell(cid, SpellId::of(ROT, 4));
    assert_ne!(w.state_hash(), before);
}

// ---- charge and strain ---------------------------------------------------

#[test]
fn injury_risk_is_zero_to_forty_then_rises_to_a_quarter() {
    use super::leycharge::injury_percent;
    assert_eq!(injury_percent(0), 0);
    assert_eq!(injury_percent(40), 0);
    assert!(injury_percent(41) <= injury_percent(70));
    assert_eq!(injury_percent(100), 25);
    assert_eq!(injury_percent(250), 25);
}

#[test]
fn limit_blocks_name_no_charge_and_full_strain() {
    use super::leycharge::limit_blocks;
    assert!(limit_blocks(1, 99).is_empty());
    assert_eq!(limit_blocks(0, 0), vec![CastBlock::NoCharge]);
    assert_eq!(limit_blocks(1, 100), vec![CastBlock::TooStrained]);
    assert_eq!(limit_blocks(0, 100).len(), 2);
}

#[test]
fn a_day_refills_one_charge_up_to_the_size_and_eases_resting_strain() {
    let mut w = hall_for(true);
    let cid = w.add_citizen(at(5, 5), Some(0));
    w.world_map.ley = 6;
    w.charge = Charge::for_region(6, 0);
    w.charge.now = 2;
    set_strain(&mut w, cid, 10);
    w.run_ley();
    assert_eq!(w.charge.now, 3);
    assert_eq!(strain(&w, cid), 9);
    w.charge.now = 6;
    w.run_ley();
    assert_eq!(w.charge.now, 6);
}

#[test]
fn a_caster_who_cast_today_keeps_their_strain_one_day() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    w.world_map.ley = 10;
    cast(&mut w, cid, SpellId::of(EMBERS, 0));
    let s = strain(&w, cid);
    w.run_ley();
    assert_eq!(strain(&w, cid), s);
    w.run_ley();
    assert_eq!(strain(&w, cid), s - 1);
}

#[test]
fn strain_tops_out_at_a_hundred() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    set_strain(&mut w, cid, 98);
    cast(&mut w, cid, SpellId::of(EMBERS, 4));
    assert_eq!(strain(&w, cid), MAX_STRAIN);
}

#[test]
fn rot_and_heavy_strain_corrupt_but_other_light_casts_do_not() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, EMBERS);
    cast(&mut w, cid, SpellId::of(EMBERS, 0));
    assert_eq!(w.charge.corruption, 0);
    set_strain(&mut w, cid, 80);
    cast(&mut w, cid, SpellId::of(EMBERS, 0));
    assert_eq!(w.charge.corruption, 1, "strain over 80 taints");
}

#[test]
fn wardings_cure_corruption_only_on_days_one_was_cast() {
    let mut w = hall_for(true);
    let cid = caster(&mut w, WARDINGS);
    w.world_map.ley = 10;
    w.charge.corruption = 5;
    w.run_ley();
    assert_eq!(w.charge.corruption, 5);
    cast(&mut w, cid, SpellId::of(WARDINGS, 0));
    w.run_ley();
    assert_eq!(w.charge.corruption, 4);
    assert!(!w.charge.warded_today);
}

#[test]
fn a_focus_gem_adds_ten_charge_to_the_pool() {
    let mut w = hall_for(true);
    w.world_map.ley = 4;
    w.run_ley();
    assert_eq!(w.charge.size, 4);
    let at0 = at(3, 3);
    w.submit(Command::AddItem {
        at: at0,
        kind: ItemKind::MagicRing,
        material: crate::material::SAPPHIRE,
    });
    w.apply_pending();
    let id = w.items.iter().next().map(|(id, _)| id).unwrap();
    w.items.get_mut(id).unwrap().magic = Some(crate::Magic::from_tiers([3, 3, 3], 1));
    w.run_ley();
    assert_eq!(w.charge.size, 14);
}

#[test]
fn charge_and_strain_are_in_the_state_hash() {
    let mut w = hall_for(true);
    let cid = w.add_citizen(at(5, 5), Some(0));
    let h0 = w.state_hash();
    w.charge.now += 1;
    let h1 = w.state_hash();
    set_strain(&mut w, cid, 3);
    let h2 = w.state_hash();
    w.charge.corruption = 4;
    let h3 = w.state_hash();
    assert!(h0 != h1 && h1 != h2 && h2 != h3);
}

// ---- The One: worn, lifted, tolled --------------------------------------

use super::TheOne;
use super::ring::{RingMark, RingWish, WornStage};
use crate::{DAYS_PER_YEAR, Death, Happened, Skills};

fn ringed() -> (World, CitizenId) {
    let mut w = hall_for(false);
    let cid = w.add_citizen(at(5, 5), Some(0));
    w.citizens.get_mut(cid).unwrap().skills = Skills::default();
    train(&mut w, cid, Labors::CRAFTING, 8);
    w.place_the_one(at(5, 5)).expect("a ring");
    (w, cid)
}

fn put_on(w: &mut World, cid: CitizenId) {
    w.submit(Command::PutOnRing { citizen: cid });
    w.apply_pending();
}

fn happened(w: &World, f: impl Fn(&Happened) -> bool) -> bool {
    w.people.history.entries().iter().any(|e| f(&e.what))
}

fn mark(w: &mut World, cid: CitizenId, days: u32, toll: u16, peak: u16) {
    w.citizens.get_mut(cid).unwrap().ring_mark = RingMark { days, toll, peak };
}

fn mark_of(w: &World, cid: CitizenId) -> RingMark {
    w.citizens.get(cid).unwrap().ring_mark
}

#[test]
fn there_is_one_ring_and_it_cannot_lie_in_a_wall() {
    let (mut w, _) = ringed();
    assert!(w.place_the_one(at(6, 5)).is_none(), "a second ring");
    let mut w = hall_for(false);
    assert!(w.place_the_one(Pos::new(50, 50, Z)).is_none());
    assert!(w.the_one().item.is_none());
}

#[test]
fn wearing_the_ring_lifts_the_best_unmaxed_labor_five_levels_capped_at_twenty() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    assert_eq!(w.the_one().wearer, Some(cid));
    let c = w.citizens.get(cid).unwrap();
    assert_eq!(c.skills.ring_labor(), Some(Labors::CRAFTING));
    assert_eq!(c.skills.level(Labors::CRAFTING), 13);
    let (mut w, cid) = ringed();
    train(&mut w, cid, Labors::CRAFTING, 17);
    put_on(&mut w, cid);
    assert_eq!(
        w.citizens.get(cid).unwrap().skills.level(Labors::CRAFTING),
        20
    );
    assert!(
        w.citizens
            .get(cid)
            .unwrap()
            .labors
            .contains(Labors::CRAFTING)
    );
}

#[test]
fn only_one_citizen_wears_it_and_a_worn_ring_is_not_free() {
    let (mut w, a) = ringed();
    let b = w.add_citizen(at(6, 5), None);
    put_on(&mut w, a);
    assert!(!w.ring_free());
    put_on(&mut w, b);
    assert_eq!(w.the_one().wearer, Some(a));
}

#[test]
fn taking_it_off_sets_it_down_and_is_written() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    w.submit(Command::TakeOffRing { citizen: cid });
    w.apply_pending();
    assert!(w.ring_free());
    assert_eq!(w.the_one().wearer, None);
    assert_eq!(w.citizens.get(cid).unwrap().skills.ring_labor(), None);
    assert_eq!(
        w.citizens.get(cid).unwrap().skills.level(Labors::CRAFTING),
        8
    );
    assert!(happened(&w, |h| matches!(h, Happened::RingRemoved { .. })));
    assert!(happened(&w, |h| matches!(h, Happened::RingWorn { .. })));
}

#[test]
fn a_wearer_of_months_will_not_give_it_up_but_can_be_forced() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    mark(&mut w, cid, 30, 20, 20);
    assert!(w.ring_grips(cid));
    w.submit(Command::TakeOffRing { citizen: cid });
    w.apply_pending();
    assert_eq!(w.the_one().wearer, Some(cid), "TakeOffRing is ignored");
    let before = w.citizens.get(cid).unwrap().feelings.stress;
    w.submit(Command::ForceOffRing { citizen: cid });
    w.apply_pending();
    assert_eq!(w.the_one().wearer, None);
    assert!(w.citizens.get(cid).unwrap().feelings.stress > before);
}

#[test]
fn wrenching_it_from_a_wearer_of_years_leaves_them_at_the_stress_ceiling() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    mark(&mut w, cid, DAYS_PER_YEAR as u32 + 1, 100, 100);
    w.submit(Command::ForceOffRing { citizen: cid });
    w.apply_pending();
    assert_eq!(
        w.citizens.get(cid).unwrap().feelings.stress,
        super::mood::STRESS_MAX
    );
}

#[test]
fn forcing_off_a_wearer_of_days_costs_nothing() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    w.submit(Command::ForceOffRing { citizen: cid });
    w.apply_pending();
    assert_eq!(w.citizens.get(cid).unwrap().feelings.stress, 0);
}

#[test]
fn the_toll_grows_by_the_stage_each_day_worn() {
    let year = DAYS_PER_YEAR as u32;
    for (days, want) in [(2, 0), (7, 1), (28, 3), (year, 5), (10 * year, 0)] {
        let (mut w, cid) = ringed();
        put_on(&mut w, cid);
        mark(&mut w, cid, days - 1, 0, 0);
        w.count_ring_day();
        assert_eq!(mark_of(&w, cid).days, days);
        assert_eq!(mark_of(&w, cid).toll, want, "day {days}");
    }
}

#[test]
fn worn_days_count_only_while_it_is_worn() {
    let (mut w, cid) = ringed();
    w.count_ring_day();
    assert_eq!(w.the_one().worn_days, 0);
    put_on(&mut w, cid);
    w.count_ring_day();
    w.count_ring_day();
    assert_eq!(w.the_one().worn_days, 2);
}

#[test]
fn the_toll_stops_at_a_thousand() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    mark(&mut w, cid, DAYS_PER_YEAR as u32 + 5, 998, 998);
    for _ in 0..5 {
        w.count_ring_day();
    }
    assert_eq!(mark_of(&w, cid).toll, 1000);
}

#[test]
fn a_master_wizard_wearing_it_takes_no_toll() {
    let (mut w, cid) = ringed();
    w.people.order.masters.push(0);
    put_on(&mut w, cid);
    for _ in 0..40 {
        w.count_ring_day();
    }
    assert_eq!(mark_of(&w, cid).days, 0);
    assert_eq!(mark_of(&w, cid).toll, 0);
}

#[test]
fn recovery_is_slow_and_stops_at_the_scar() {
    let (mut w, cid) = ringed();
    mark(&mut w, cid, 100, 500, 500);
    w.count_ring_day();
    assert!(mark_of(&w, cid).toll < 500);
    assert!(mark_of(&w, cid).toll >= 498, "one or two a day");
    for _ in 0..800 {
        w.count_ring_day();
    }
    assert_eq!(mark_of(&w, cid).toll, 125, "peak squared over 2000");
}

#[test]
fn the_decline_stages_follow_days_worn() {
    let year = DAYS_PER_YEAR as u32;
    let at_days = |days| RingMark {
        days,
        toll: 0,
        peak: 0,
    };
    assert_eq!(at_days(6).stage(), WornStage::Days);
    assert_eq!(at_days(7).stage(), WornStage::Weeks);
    assert_eq!(at_days(28).stage(), WornStage::Months);
    assert_eq!(at_days(year).stage(), WornStage::Years);
    assert_eq!(at_days(10 * year).stage(), WornStage::Decades);
    assert!(!at_days(6).longs() && at_days(7).longs());
    assert!(at_days(10 * year).keeps_alive() && !at_days(year).keeps_alive());
}

#[test]
fn someone_who_wore_it_for_weeks_longs_for_it_and_others_may_covet() {
    let (mut w, cid) = ringed();
    assert_eq!(w.ring_wish(cid), None);
    mark(&mut w, cid, 7, 0, 0);
    assert_eq!(w.ring_wish(cid), Some(RingWish::Longs));
    put_on(&mut w, cid);
    assert_eq!(w.ring_wish(cid), None, "the wearer wants nothing");
}

#[test]
fn a_snatch_is_harder_the_longer_the_ring_has_been_worn() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    let pct = |w: &mut World, days| {
        mark(w, cid, days, 0, 0);
        w.snatch_percent(cid)
    };
    let year = DAYS_PER_YEAR as u32;
    assert_eq!(pct(&mut w, 0), 50);
    assert_eq!(pct(&mut w, 7), 50);
    assert_eq!(pct(&mut w, 28), 20);
    assert_eq!(pct(&mut w, year), 20);
    assert_eq!(pct(&mut w, 10 * year), 8);
}

#[test]
fn a_wearer_who_dies_drops_it_where_they_fall() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    w.kill(cid, Death::Bled);
    assert_eq!(w.the_one().wearer, None);
    assert!(w.ring_free());
    assert!(happened(&w, |h| matches!(h, Happened::RingRemoved { .. })));
}

#[test]
fn a_raider_killing_blow_takes_the_ring_about_half_the_time() {
    let mut w = scene(2, 2);
    let rid = w.raiders.iter().next().map(|(id, _)| id).unwrap();
    let pos = w.raiders.get(rid).unwrap().pos;
    let (mut took, mut kept) = (0, 0);
    for t in 0..80u64 {
        w.tick = t * 7;
        if w.the_one.item.is_none() {
            w.the_one = TheOne::default();
            w.place_the_one(pos).expect("room for the ring");
        }
        w.raiders.get_mut(rid).unwrap().loot = None;
        w.raiders_take_ring(Some(0), rid);
        if w.the_one.item.is_none() {
            took += 1;
        } else {
            kept += 1;
        }
    }
    assert!(took > 15 && kept > 15, "took {took}, kept {kept}");
    assert!(happened(&w, |h| matches!(h, Happened::RingTaken { .. })));
}

#[test]
fn a_loaded_raider_cannot_take_a_second_prize() {
    let mut w = scene(2, 2);
    let rid = w.raiders.iter().next().map(|(id, _)| id).unwrap();
    let pos = w.raiders.get(rid).unwrap().pos;
    if w.the_one.item.is_none() {
        w.place_the_one(pos).unwrap();
    }
    w.raiders.get_mut(rid).unwrap().loot = Some(super::raid::Loot::TheOne);
    for t in 0..40u64 {
        w.tick = t;
        w.raiders_take_ring(None, rid);
    }
    assert!(w.the_one.item.is_some());
}

#[test]
fn the_ring_state_is_in_the_hash() {
    let (mut w, cid) = ringed();
    let h0 = w.state_hash();
    put_on(&mut w, cid);
    let h1 = w.state_hash();
    w.count_ring_day();
    let h2 = w.state_hash();
    assert!(h0 != h1 && h1 != h2);
}
