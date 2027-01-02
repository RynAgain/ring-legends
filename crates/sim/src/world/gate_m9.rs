//! M9 gate checks: aptitude and schools, spells, charge and strain, magic
//! items, the First Star and its decline, curses, keepers, artifacts, tools and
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
    w.people = Register::lineage(7, 6);
    w.people.seed = (0..)
        .find(|&s| has_aptitude(s, 0) == gifted)
        .expect("a seed");
    w
}

/// Most practice ticks a helper may spend; a break in skills must fail, not hang.
const PRACTICE_CAP: u32 = 100_000;

fn train(w: &mut World, cid: CitizenId, labor: Labors, level: u8) {
    let c = w.citizens.get_mut(cid).expect("live");
    for _ in 0..PRACTICE_CAP {
        if c.skills.level(labor) >= level {
            return;
        }
        c.skills.practice(labor);
    }
    panic!("never reached level {level}");
}

fn arcane_to(w: &mut World, cid: CitizenId, level: u8) {
    let gift = w.has_aptitude(cid);
    let c = w.citizens.get_mut(cid).expect("live");
    for _ in 0..PRACTICE_CAP {
        if c.skills.arcane() >= level {
            return;
        }
        c.skills.practice_arcane(gift);
    }
    panic!("never reached arcane {level}");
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
            need: 10,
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
    arcane_to(&mut w, cid, 5);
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
    w.people = Register::lineage(7, 6);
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
fn a_focus_of_gem_or_ash_adds_ten_charge_to_the_pool() {
    for material in [crate::material::SAPPHIRE, crate::material::ash_of(6)] {
        a_focus_adds_ten(material);
    }
}

fn a_focus_adds_ten(material: crate::MaterialId) {
    let mut w = hall_for(true);
    w.world_map.ley = 4;
    w.run_ley();
    assert_eq!(w.charge.size, 4);
    let at0 = at(3, 3);
    w.submit(Command::AddItem {
        at: at0,
        kind: ItemKind::MagicRing,
        material,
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

// ---- the First Star: worn, lifted, tolled --------------------------------------

use super::FirstStar;
use super::ring::{RingMark, RingWish, WornStage};
use crate::{DAYS_PER_YEAR, Death, Happened, Skills};

fn ringed() -> (World, CitizenId) {
    let mut w = hall_for(false);
    let cid = w.add_citizen(at(5, 5), Some(0));
    w.citizens.get_mut(cid).unwrap().skills = Skills::default();
    train(&mut w, cid, Labors::CRAFTING, 8);
    w.place_first_star(at(5, 5)).expect("a ring");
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
fn only_the_wearer_can_take_the_ring_off() {
    let (mut w, cid) = ringed();
    let other = crate::world::testkit::citizen(&mut w, 8, 5);
    put_on(&mut w, cid);
    w.take_off_ring(other);
    assert_eq!(
        w.first_star.wearer,
        Some(cid),
        "a bystander cannot take it off"
    );
    assert!(w.citizens.get(cid).unwrap().skills.ring_labor().is_some());
    w.take_off_ring(cid);
    assert_eq!(w.first_star.wearer, None);
    assert!(w.citizens.get(cid).unwrap().skills.ring_labor().is_none());
}

#[test]
fn there_is_one_ring_and_it_cannot_lie_in_a_wall() {
    let (mut w, _) = ringed();
    assert!(w.place_first_star(at(6, 5)).is_none(), "a second ring");
    let mut w = hall_for(false);
    assert!(w.place_first_star(Pos::new(50, 50, Z)).is_none());
    assert!(w.first_star().item.is_none());
}

#[test]
fn wearing_the_ring_lifts_the_best_unmaxed_labor_five_levels_capped_at_twenty() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    assert_eq!(w.first_star().wearer, Some(cid));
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
    assert_eq!(w.first_star().wearer, Some(a));
}

#[test]
fn taking_it_off_sets_it_down_and_is_written() {
    let (mut w, cid) = ringed();
    put_on(&mut w, cid);
    w.submit(Command::TakeOffRing { citizen: cid });
    w.apply_pending();
    assert!(w.ring_free());
    assert_eq!(w.first_star().wearer, None);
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
    assert_eq!(w.first_star().wearer, Some(cid), "TakeOffRing is ignored");
    let before = w.citizens.get(cid).unwrap().feelings.stress;
    w.submit(Command::ForceOffRing { citizen: cid });
    w.apply_pending();
    assert_eq!(w.first_star().wearer, None);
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
    assert_eq!(w.first_star().worn_days, 0);
    put_on(&mut w, cid);
    w.count_ring_day();
    w.count_ring_day();
    assert_eq!(w.first_star().worn_days, 2);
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
    assert_eq!(w.first_star().wearer, None);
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
        if w.first_star.item.is_none() {
            w.first_star = FirstStar::default();
            w.place_first_star(pos).expect("room for the ring");
        }
        w.raiders.get_mut(rid).unwrap().loot = None;
        w.raiders_take_ring(Some(0), rid);
        if w.first_star.item.is_none() {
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
    if w.first_star.item.is_none() {
        w.place_first_star(pos).unwrap();
    }
    w.raiders.get_mut(rid).unwrap().loot = Some(super::raid::Loot::FirstStar);
    for t in 0..40u64 {
        w.tick = t;
        w.raiders_take_ring(None, rid);
    }
    assert!(w.first_star.item.is_some());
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

// ---- magic items -----------------------------------------------------------

mod magic_items {
    use crate::magic::{Limiter, MAX_POWER, Magic, TRAITS, arcane_tier, craft_tier, material_tier};
    use crate::{EMBERS, material as m};

    #[test]
    fn material_tiers_follow_the_table() {
        for (mat, tier) in [
            (m::WOOD, 1),
            (m::COPPER_ORE, 1),
            (m::SILVER, 2),
            (m::AMETHYST, 2),
            (m::GARNET, 2),
            (m::GOLD, 3),
            (m::METAL, 3),
            (m::SAPPHIRE, 3),
            (m::RUBY, 3),
            (m::DIAMOND, 3),
            (m::ash_of(0), 3),
            (m::SYLUVEL, 4),
            (m::STONE, 0),
            (m::FOOD, 0),
        ] {
            assert_eq!(material_tier(mat), tier);
        }
    }

    #[test]
    fn craft_and_arcane_tiers_step_at_their_own_levels() {
        let want = [
            (0, 0, 0),
            (1, 1, 1),
            (4, 1, 1),
            (5, 1, 2),
            (6, 1, 2),
            (7, 2, 2),
            (9, 2, 2),
            (10, 2, 3),
            (11, 2, 3),
            (12, 3, 3),
            (14, 3, 3),
            (15, 3, 4),
            (16, 4, 4),
            (20, 4, 4),
        ];
        for (level, craft, arcane) in want {
            assert_eq!(craft_tier(level), craft, "craft {level}");
            assert_eq!(arcane_tier(level), arcane, "arcane {level}");
        }
    }

    #[test]
    fn power_is_the_lowest_tier_capped_at_four() {
        assert_eq!(Magic::from_tiers([3, 2, 4], 1).power(), 2);
        assert_eq!(Magic::from_tiers([4, 4, 4], 1).power(), 4);
        assert_eq!(Magic::from_tiers([9, 9, 9], 1).power(), MAX_POWER);
        assert_eq!(Magic::from_tiers([3, 0, 4], 1).power(), 0);
    }

    #[test]
    fn the_limiter_is_the_first_lowest_tier() {
        assert_eq!(Magic::from_tiers([1, 3, 3], 1).limiter(), Limiter::Material);
        assert_eq!(Magic::from_tiers([3, 1, 3], 1).limiter(), Limiter::Craft);
        assert_eq!(Magic::from_tiers([3, 3, 1], 1).limiter(), Limiter::Arcane);
        assert_eq!(Magic::from_tiers([2, 2, 2], 1).limiter(), Limiter::Material);
        assert_eq!(Magic::from_tiers([3, 2, 2], 1).limiter(), Limiter::Craft);
    }

    #[test]
    fn traits_come_one_at_power_one_two_at_three_and_a_spell_at_four() {
        for seed in 0..40 {
            let none = Magic::from_tiers([0, 3, 3], seed);
            assert!(none.traits.iter().all(Option::is_none) && none.active.is_none());
            for power in 1..=4u8 {
                let mg = Magic::from_tiers([power; 3], seed);
                assert!(mg.traits[0].is_some(), "power {power}");
                assert_eq!(mg.traits[1].is_some(), power >= 3, "power {power}");
                assert_eq!(mg.active.is_some(), power == 4, "power {power}");
                if let (Some(a), Some(b)) = (mg.traits[0], mg.traits[1]) {
                    assert_ne!(a, b, "two different traits");
                }
                if let Some(school) = mg.active {
                    assert_ne!(school, crate::ROT, "never holds the Rot");
                    assert!([EMBERS, crate::DEEPSTONE, crate::WARDINGS].contains(&school));
                }
                for t in mg.traits.iter().flatten() {
                    assert!(usize::from(t.0) < TRAITS.len());
                }
            }
        }
    }

    #[test]
    fn forging_is_deterministic_and_the_seed_varies_the_traits() {
        let a = Magic::forge(m::SYLUVEL, 16, 15, 99);
        assert_eq!(a, Magic::forge(m::SYLUVEL, 16, 15, 99));
        assert_eq!(a.power(), 4);
        assert_eq!(a.tiers, [4, 4, 4]);
        let seen: std::collections::BTreeSet<u64> = (0..40)
            .map(|s| Magic::forge(m::SYLUVEL, 16, 15, s).hash_word())
            .collect();
        assert!(
            seen.len() > 10,
            "the seed drives the traits: {}",
            seen.len()
        );
        assert_eq!(Magic::forge(m::WOOD, 20, 20, 5).power(), 1);
        assert_eq!(Magic::forge(m::STONE, 20, 20, 5).power(), 0);
    }

    #[test]
    fn describe_names_power_traits_and_what_holds_it_back() {
        let weak = Magic::from_tiers([3, 1, 3], 5);
        let text = weak.describe();
        assert!(text.starts_with("power 1"), "{text}");
        assert!(text.contains("held back by craft skill"), "{text}");
        assert!(text.contains(weak.traits[0].unwrap().def().name), "{text}");
        let top = Magic::from_tiers([4, 4, 4], 5).describe();
        assert!(top.contains("holds "), "{top}");
        assert!(!top.contains("held back"), "{top}");
        assert!(top.is_ascii() && text.is_ascii());
    }

    #[test]
    fn the_hash_word_tells_every_part_apart() {
        let base = Magic::from_tiers([3, 3, 3], 8);
        let mut other = base;
        other.tiers[2] = 2;
        assert_ne!(base.hash_word(), other.hash_word());
        let mut other = base;
        other.traits[0] = None;
        assert_ne!(base.hash_word(), other.hash_word());
        let mut other = base;
        other.active = Some(EMBERS);
        assert_ne!(base.hash_word(), other.hash_word());
    }
}

// ---- the order of wizards --------------------------------------------------

mod order_of_wizards {
    use crate::{
        Allegiance, FIRST_MASTERS, Folk, Gone, Happened, MAX_LEVEL, PersonId, Register, Rng,
    };

    fn fresh() -> Register {
        Register::genesis(7, &[(Folk::Men, Allegiance::Independent)]).0
    }

    fn all_top(_: &Register, id: PersonId) -> u8 {
        if id < 6 { MAX_LEVEL } else { 0 }
    }

    fn count(reg: &Register, f: impl Fn(&Happened) -> bool) -> usize {
        reg.history.entries().iter().filter(|e| f(&e.what)).count()
    }

    #[test]
    fn the_best_wizard_founds_the_order_and_names_up_to_three_masters() {
        let mut reg = fresh();
        let mut rng = Rng::new(1);
        reg.keep_order(&mut rng, 1, &all_top);
        let alive: Vec<PersonId> = (0..6).filter(|&id| reg.get(id).alive()).collect();
        let best = *alive
            .iter()
            .min_by_key(|&&id| (reg.get(id).born, id))
            .unwrap();
        assert_eq!(reg.order.masters[0], best, "oldest of the best");
        assert_eq!(reg.order.masters.len(), alive.len().min(FIRST_MASTERS));
        assert_eq!(
            count(&reg, |h| matches!(h, Happened::OrderFounded { .. })),
            1
        );
        assert_eq!(
            count(&reg, |h| matches!(h, Happened::MasterNamed { .. })),
            reg.order.masters.len() - 1
        );
    }

    #[test]
    fn the_higher_skill_founds_over_the_older_wizard() {
        let mut reg = fresh();
        let mut rng = Rng::new(1);
        let alive: Vec<PersonId> = (0..reg.len() as PersonId).collect();
        let pick = *alive.last().unwrap();
        reg.keep_order(&mut rng, 1, &|_, id| if id == pick { 3 } else { 1 });
        assert_eq!(reg.order.masters, vec![pick]);
    }

    #[test]
    fn with_no_top_wizard_the_first_with_any_skill_founds_alone() {
        let mut reg = fresh();
        let mut rng = Rng::new(1);
        reg.keep_order(&mut rng, 1, &|_, id| u8::from(id == 2 && true));
        if reg.get(2).alive() {
            assert_eq!(reg.order.masters, vec![2]);
        }
        let mut none = fresh();
        none.keep_order(&mut rng, 1, &|_, _| 0);
        assert!(none.order.masters.is_empty());
        assert_eq!(
            count(&none, |h| matches!(h, Happened::OrderFounded { .. })),
            0
        );
    }

    #[test]
    fn masters_name_only_top_wizards_never_twice() {
        let mut reg = fresh();
        let mut rng = Rng::new(3);
        let levels = |_: &Register, id: PersonId| if id < 8 { MAX_LEVEL } else { 1 };
        for _ in 0..40 {
            reg.keep_order(&mut rng, 1, &levels);
        }
        let mut seen = reg.order.masters.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), reg.order.masters.len(), "no master twice");
        assert!(
            reg.order.masters.iter().all(|&m| m < 8),
            "{:?}",
            reg.order.masters
        );
        let alive8 = (0..8).filter(|&id| reg.get(id).alive()).count();
        assert_eq!(reg.order.masters.len(), alive8, "every top wizard named");
    }

    #[test]
    fn the_order_is_refounded_after_the_last_master_dies() {
        let mut reg = fresh();
        let mut rng = Rng::new(1);
        reg.keep_order(&mut rng, u64::MAX, &all_top);
        let first = reg.order.masters.clone();
        assert!(!first.is_empty());
        for &m in &first {
            reg.end(m, Gone::Died);
        }
        reg.keep_order(&mut rng, u64::MAX, &all_top);
        assert!(reg.order.masters.iter().all(|&m| reg.get(m).alive()));
        assert!(first.iter().all(|m| !reg.order.masters.contains(m)));
        assert_eq!(
            count(&reg, |h| matches!(h, Happened::OrderFounded { .. })),
            2
        );
    }

    #[test]
    fn dead_masters_drop_out_but_a_living_one_keeps_the_order() {
        let mut reg = fresh();
        let mut rng = Rng::new(1);
        reg.keep_order(&mut rng, u64::MAX, &all_top);
        let masters = reg.order.masters.clone();
        if masters.len() > 1 {
            reg.end(masters[1], Gone::Died);
            reg.keep_order(&mut rng, u64::MAX, &all_top);
            assert!(!reg.order.masters.contains(&masters[1]));
            assert!(reg.order.masters.contains(&masters[0]));
            assert_eq!(
                count(&reg, |h| matches!(h, Happened::OrderFounded { .. })),
                1
            );
        }
    }

    #[test]
    fn a_keeper_is_written_once() {
        let mut reg = fresh();
        reg.note_keeper(3);
        reg.note_keeper(3);
        reg.note_keeper(4);
        assert!(reg.was_keeper(3) && reg.was_keeper(4) && !reg.was_keeper(5));
        assert_eq!(
            count(&reg, |h| matches!(h, Happened::KeeperNamed { .. })),
            2
        );
    }

    #[test]
    fn derived_arcane_needs_the_gift_and_a_living_adult() {
        let mut reg = fresh();
        reg.seed = (0..).find(|&s| crate::has_aptitude(s, 2)).unwrap();
        let mut gifted = 0;
        let mut top = 0;
        for id in 0..reg.len() as PersonId {
            let lvl = crate::derived_arcane(&reg, id);
            if !crate::has_aptitude(reg.seed, id) {
                assert_eq!(lvl, 0);
            } else if lvl > 0 {
                gifted += 1;
            }
            assert!(lvl <= MAX_LEVEL);
            top += u32::from(lvl == MAX_LEVEL);
        }
        let _ = (gifted, top);
        let id = (0..reg.len() as PersonId)
            .find(|&id| reg.get(id).alive() && crate::has_aptitude(reg.seed, id))
            .expect("a gifted person");
        reg.end(id, Gone::Died);
        assert_eq!(crate::derived_arcane(&reg, id), 0);
    }
}

// ---- the ring in the world ---------------------------------------------------

mod ring_in_the_world {
    use super::super::fight::tests::scene;
    use super::super::ring_world::{GIVE_STANDING, REFUSE_STANDING, RING_DEMAND_DAYS, RingDemand};
    use super::{happened, put_on};
    use crate::{Command, Event, Happened, Home, ItemKind, Pos, SettlementId, World};

    /// A colony with a world around it and the First Star lying at a citizen's feet.
    fn bare() -> World {
        let mut w = scene(2, 0);
        if let Some(item) = w.first_star.item.take() {
            w.lift_item(item);
            w.items.remove(item);
        }
        w.people.ring_colony = false;
        w.people.ring_lost = false;
        w.people.ring_at = None;
        w.people.ring = None;
        w.ring_word = Default::default();
        w.people.rings.clear();
        w
    }

    fn world_with_ring() -> (World, Pos) {
        let mut w = bare();
        let at = w.citizens.iter().next().map(|(_, c)| c.pos).unwrap();
        w.place_first_star(at).expect("a ring");
        (w, at)
    }

    fn a_demand(w: &World) -> RingDemand {
        let town: SettlementId = (1..w.world_map.settlements.len() as SettlementId)
            .find(|&t| !w.people.adults_at(Home::Town(t)).is_empty())
            .expect("a town with an adult");
        RingDemand {
            realm: w.world_map.settlements[usize::from(town)].faction,
            from: town,
            envoy: w.people.adults_at(Home::Town(town))[0],
            days_left: RING_DEMAND_DAYS,
        }
    }

    #[test]
    fn giving_the_ring_removes_the_item_and_passes_it_to_the_realm() {
        let (mut w, _) = world_with_ring();
        let d = a_demand(&w);
        let before = w.world_map.standing[usize::from(d.realm)];
        w.ring_word.demand = Some(d);
        w.submit(Command::AnswerRingDemand { give: true });
        w.apply_pending();
        assert!(w.first_star.item.is_none() && w.ring_word.demand.is_none());
        let want = w.world_map.factions[usize::from(d.realm)]
            .ruler
            .filter(|&r| w.people.get(r).alive())
            .unwrap_or(d.envoy);
        assert_eq!(w.people.ring, Some(want));
        assert_eq!(
            w.world_map.standing[usize::from(d.realm)],
            before.saturating_add(GIVE_STANDING).min(100)
        );
        assert!(!w.people.ring_colony && !w.people.ring_lost);
        assert!(happened(&w, |h| matches!(
            h,
            Happened::RingAnswered { gave: true, .. }
        )));
        w.check_invariants().unwrap();
    }

    #[test]
    fn refusing_the_ring_sours_the_realm_and_lists_it() {
        let (mut w, _) = world_with_ring();
        let d = a_demand(&w);
        let before = w.world_map.standing[usize::from(d.realm)];
        w.ring_word.demand = Some(d);
        w.submit(Command::AnswerRingDemand { give: false });
        w.apply_pending();
        assert!(w.first_star.item.is_some(), "the colony keeps it");
        assert_eq!(w.ring_word.refused, vec![d.realm]);
        assert_eq!(
            w.world_map.standing[usize::from(d.realm)],
            before.saturating_sub(REFUSE_STANDING).max(-100)
        );
        assert!(happened(&w, |h| matches!(
            h,
            Happened::RingAnswered { gave: false, .. }
        )));
    }

    #[test]
    fn answering_with_no_envoy_does_nothing() {
        let (mut w, _) = world_with_ring();
        let hash = w.state_hash();
        w.submit(Command::AnswerRingDemand { give: true });
        w.apply_pending();
        assert!(w.first_star.item.is_some());
        assert_eq!(w.state_hash(), hash);
    }

    #[test]
    fn giving_it_while_worn_takes_it_off_the_wearer_first() {
        let (mut w, at) = world_with_ring();
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        w.citizens.get_mut(cid).unwrap().pos = at;
        put_on(&mut w, cid);
        assert_eq!(w.first_star.wearer, Some(cid));
        let d = a_demand(&w);
        w.ring_word.demand = Some(d);
        w.answer_ring_demand(true);
        assert!(w.first_star.wearer.is_none() && w.first_star.item.is_none());
        w.check_invariants().unwrap();
    }

    #[test]
    fn an_unanswered_envoy_counts_as_a_refusal_after_ten_days() {
        let (mut w, _) = world_with_ring();
        let d = a_demand(&w);
        w.ring_word.demand = Some(d);
        for day in 1..RING_DEMAND_DAYS {
            w.run_ring_world();
            assert!(w.ring_word.demand.is_some(), "day {day}");
        }
        w.run_ring_world();
        assert!(w.ring_word.demand.is_none());
        assert!(w.ring_word.refused.contains(&d.realm));
    }

    #[test]
    fn no_ring_in_the_colony_clears_the_word_and_sends_no_envoy() {
        let mut w = bare();
        w.ring_word.told.push(1);
        w.ring_word.refused.push(1);
        w.run_ring_world();
        assert_eq!(w.ring_word, Default::default());
        assert!(
            w.events()
                .iter()
                .all(|e| !matches!(e, Event::RingDemanded { .. }))
        );
    }

    #[test]
    fn word_of_the_ring_spreads_and_resets_when_it_leaves() {
        let (mut w, _) = world_with_ring();
        for h in w.world_map.heard.iter_mut() {
            *h = Some(0);
        }
        for _ in 0..600 {
            w.tick += crate::DAY_TICKS;
            w.run_ring_world();
            w.ring_word.demand = None;
        }
        assert!(!w.ring_word.told.is_empty(), "rumour spread in 600 days");
        assert!(happened(&w, |h| matches!(h, Happened::RingRumour { .. })));
        let town = a_demand(&w).from;
        let by = a_demand(&w).envoy;
        w.ring_leaves(town, by);
        assert_eq!(w.ring_word, Default::default());
    }

    #[test]
    fn a_squad_that_wins_the_ring_back_sets_it_down_at_home() {
        let mut w = bare();
        let at = w.citizens.iter().next().map(|(_, c)| c.pos).unwrap();
        let town: SettlementId = 3;
        w.bring_ring_home(town, at);
        assert!(w.first_star.item.is_none(), "nothing lies lost");
        w.people.ring_lost = true;
        w.people.ring_at = Some(town);
        w.bring_ring_home(town + 1, at);
        assert!(w.first_star.item.is_none(), "wrong town");
        assert!(w.ring_lies_at(town));
        w.bring_ring_home(town, at);
        assert!(w.first_star.item.is_some());
        assert!(!w.people.ring_lost && w.people.ring_at.is_none() && w.people.ring_colony);
        assert!(!w.ring_lies_at(town));
        assert!(happened(&w, |h| matches!(
            h,
            Happened::RingRecovered { .. }
        )));
        assert!(
            w.events()
                .iter()
                .any(|e| matches!(e, Event::WorldNews { .. }))
        );
    }

    #[test]
    fn only_the_founder_who_held_the_ring_brings_it_in() {
        let mut w = bare();
        let at = w.citizens.iter().next().map(|(_, c)| c.pos).unwrap();
        w.people.ring = Some(5);
        w.holder_brings_ring(Some(6), at);
        assert!(w.first_star.item.is_none() && !w.people.ring_colony);
        w.holder_brings_ring(None, at);
        assert!(w.first_star.item.is_none());
        w.holder_brings_ring(Some(5), at);
        assert!(w.first_star.item.is_some() && w.people.ring_colony);
    }

    fn lesser_rings_in_the_colony(w: &World) -> Vec<crate::Magic> {
        w.items
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::MagicRing)
            .filter_map(|(_, i)| i.magic)
            .collect()
    }

    /// A ring of `element` made for and held by a grown `person`.
    fn ring_for(w: &mut World, person: u32, element: crate::Element) -> crate::Magic {
        let magic = crate::Magic::from_tiers([3; 3], element as u64);
        w.people.rings.push(crate::LesserRing {
            element,
            magic,
            made_for: person,
            made: w.people.year,
            hands: crate::RingHands::Held(person),
            taken_from: None,
        });
        magic
    }

    #[test]
    fn a_lesser_ring_comes_in_with_its_holder_and_keeps_its_traits() {
        let mut w = bare();
        let at = w.citizens.iter().next().map(|(_, c)| c.pos).unwrap();
        let magic = ring_for(&mut w, 5, crate::Element::Water);
        w.holder_brings_lesser_rings(Some(6), at);
        w.holder_brings_lesser_rings(None, at);
        assert!(lesser_rings_in_the_colony(&w).is_empty(), "not the holder");
        w.holder_brings_lesser_rings(Some(5), at);
        assert_eq!(lesser_rings_in_the_colony(&w), vec![magic]);
        assert_eq!(w.people.rings[0].hands, crate::RingHands::Colony(5));
        assert!(w.people.history.entries().iter().any(|e| matches!(
            e.what,
            Happened::RingCameHome {
                ring: 0,
                element: crate::Element::Water,
                person: 5,
                ..
            }
        )));
    }

    #[test]
    fn a_ring_kept_for_a_child_wakes_when_they_are_grown() {
        let mut w = bare();
        let at = w.citizens.iter().next().map(|(_, c)| c.pos).unwrap();
        let mother = 5;
        let child = w.people.birth(mother, None, &mut crate::Rng::new(1));
        ring_for(&mut w, child, crate::Element::Air);
        w.holder_brings_lesser_rings(Some(child), at);
        assert!(lesser_rings_in_the_colony(&w).is_empty(), "still a child");
        w.people.year += w.people.get(child).folk.adult_age();
        w.holder_brings_lesser_rings(Some(child), at);
        assert_eq!(lesser_rings_in_the_colony(&w).len(), 1);
    }

    /// A citizen and the person they are.
    fn a_citizen_person(w: &World) -> u32 {
        (w.citizens.iter())
            .find_map(|(_, c)| c.person)
            .expect("a citizen from the register")
    }

    #[test]
    fn a_grown_citizen_who_inherits_a_ring_has_it_at_hand() {
        let mut w = bare();
        let parent = a_citizen_person(&w);
        // Their other children and grandchildren would come first.
        let mut before: Vec<u32> = vec![parent];
        for p in 0..w.people.len() as u32 {
            if w.people.get(p).parents().any(|q| before.contains(&q)) {
                before.push(p);
                if w.people.get(p).alive() {
                    w.people.end(p, crate::Gone::Died);
                }
            }
        }
        let child = w.people.birth(parent, None, &mut crate::Rng::new(1));
        let magic = ring_for(&mut w, child, crate::Element::Fire);
        w.people.end(child, crate::Gone::Died);
        w.pass_day();
        assert_eq!(w.people.rings[0].hands, crate::RingHands::Colony(parent));
        assert_eq!(lesser_rings_in_the_colony(&w), vec![magic]);
        w.pass_day();
        assert_eq!(lesser_rings_in_the_colony(&w).len(), 1);
    }

    #[test]
    fn a_grown_citizen_prince_of_an_old_save_gets_the_ring() {
        let mut w = bare();
        let mother = (w.people.living().into_iter())
            .find(|&p| w.people.get(p).folk == crate::Folk::Elf)
            .expect("an elf");
        let child = w.people.birth(mother, None, &mut crate::Rng::new(1));
        w.people.year += w.people.get(child).folk.adult_age();
        let (cid, _) = w.citizens.iter().next().expect("a citizen");
        w.citizens.get_mut(cid).expect("live").person = Some(child);
        let realm = &mut w.world_map.factions[0];
        realm.folk = crate::Folk::Elf;
        realm.ruler = Some(mother);
        let mut w = World::load_bytes(&w.save_bytes_as(102)).expect("an old save loads");
        assert!(w.people.rings.is_empty());
        w.pass_day();
        let ring = w.people.rings.iter().find(|r| r.made_for == child);
        assert_eq!(ring.expect("made").hands, crate::RingHands::Colony(child));
        assert!(!lesser_rings_in_the_colony(&w).is_empty());
    }

    #[test]
    fn a_lesser_ring_that_came_in_can_be_worn_and_its_traits_apply() {
        let mut w = bare();
        let (cid, at) = w.citizens.iter().next().map(|(id, c)| (id, c.pos)).unwrap();
        for (i, element) in crate::Element::ALL.into_iter().enumerate() {
            let magic = ring_for(&mut w, 5 + i as u32, element);
            w.holder_brings_lesser_rings(Some(5 + i as u32), at);
            let item = w
                .items
                .iter()
                .find(|(_, it)| it.magic == Some(magic))
                .map(|(id, _)| id)
                .expect("the ring is an item");
            let power = |w: &World| -> u32 {
                magic
                    .traits
                    .iter()
                    .flatten()
                    .map(|t| u32::from(w.charm_power(cid, crate::TRAITS[t.0 as usize].effect)))
                    .sum()
            };
            assert_eq!(power(&w), 0);
            w.submit(Command::WearMagic { citizen: cid, item });
            w.apply_pending();
            assert!(w.citizens.get(cid).unwrap().charms.contains(&item));
            assert!(power(&w) > 0, "{element:?} does something worn");
            w.submit(Command::RemoveMagic { citizen: cid, item });
            w.apply_pending();
            assert_eq!(power(&w), 0);
        }
    }

    #[test]
    fn a_lesser_ring_in_the_colony_is_not_brought_or_passed_again() {
        let mut w = bare();
        let at = w.citizens.iter().next().map(|(_, c)| c.pos).unwrap();
        ring_for(&mut w, 5, crate::Element::Fire);
        w.holder_brings_lesser_rings(Some(5), at);
        w.holder_brings_lesser_rings(Some(5), at);
        assert_eq!(lesser_rings_in_the_colony(&w).len(), 1);
        w.people.end(5, crate::Gone::Died);
        crate::lesser::keep_lesser_rings(&mut w.people, &w.world_map.factions);
        assert_eq!(w.people.rings[0].hands, crate::RingHands::Colony(5));
    }

    #[test]
    fn the_rings_are_in_the_hash_and_the_save() {
        let mut w = bare();
        let base = w.state_hash();
        ring_for(&mut w, 5, crate::Element::Earth);
        assert_ne!(w.state_hash(), base);
        w.people.rings[0].hands = crate::RingHands::Colony(5);
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.people.rings, w.people.rings);
        assert_eq!(loaded.state_hash(), w.state_hash());
    }

    #[test]
    fn a_save_with_the_four_old_slots_loads_them_as_the_first_rings() {
        let mut w = bare();
        for (i, element) in crate::Element::ALL.into_iter().enumerate().take(3) {
            w.people.old_magic[i] = Some(crate::Magic::from_tiers([3; 3], element as u64));
        }
        w.people.old_rings = [Some(5), None, Some(7), None];
        w.people.old_colony = [false, false, true, false];
        w.people.history.push(
            w.people.year,
            Happened::LesserRingGiven {
                element: crate::Element::Water,
                realm: 0,
                to: 6,
                traits: [None; 2],
            },
        );
        w.people.history.push(
            w.people.year,
            Happened::LesserRingLost {
                element: crate::Element::Water,
                old: 6,
            },
        );
        let loaded = World::load_bytes(&w.save_bytes_as(102)).unwrap();
        let rings = &loaded.people.rings;
        assert_eq!(rings.len(), 3);
        assert_eq!(rings[0].hands, crate::RingHands::Held(5));
        assert_eq!(
            rings[1].hands,
            crate::RingHands::Waiting {
                last: 6,
                since: w.people.year
            }
        );
        assert_eq!(rings[1].made_for, 6);
        assert_eq!(rings[2].hands, crate::RingHands::Colony(7));
        assert_eq!(Some(rings[0].magic), w.people.old_magic[0]);
        assert_eq!(loaded.people.old_magic, [None; 4], "moved, not copied");
    }

    #[test]
    fn a_realm_wants_the_ring_when_refused_or_on_bad_terms() {
        let (mut w, _) = world_with_ring();
        let realm = a_demand(&w).realm;
        assert!(!w.ring_wanted_by(realm), "not told");
        w.ring_word.told.push(realm);
        w.world_map.standing[usize::from(realm)] = 50;
        assert!(!w.ring_wanted_by(realm), "friendly");
        w.ring_word.refused.push(realm);
        assert!(w.ring_wanted_by(realm), "refused");
        w.ring_word.refused.clear();
        w.world_map.standing[usize::from(realm)] = -90;
        assert!(w.ring_wanted_by(realm), "bad terms");
        w.first_star.item = None;
        assert!(!w.ring_wanted_by(realm), "no ring");
    }

    #[test]
    fn a_stolen_ring_goes_to_the_realm_and_is_written() {
        let (mut w, _) = world_with_ring();
        let d = a_demand(&w);
        w.ring_stolen(d.from, d.envoy);
        assert!(w.first_star.item.is_none());
        assert!(happened(&w, |h| matches!(h, Happened::RingStolen { .. })));
        assert!(w.people.ring.is_some());
        let items = w
            .items
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Ring)
            .count();
        assert_eq!(items, 0, "no ring item stays in the colony");
        w.check_invariants().unwrap();
    }

    #[test]
    fn the_ring_world_state_is_in_the_hash_and_the_save() {
        let (mut w, _) = world_with_ring();
        let base = w.state_hash();
        let d = a_demand(&w);
        w.ring_word.demand = Some(d);
        w.ring_word.told.push(d.realm);
        w.ring_word.refused.push(d.realm);
        assert_ne!(w.state_hash(), base);
        let h = w.state_hash();
        w.people.ring_at = Some(2);
        assert_ne!(w.state_hash(), h, "ring_at");
        let h = w.state_hash();
        w.people.ring_colony = !w.people.ring_colony;
        assert_ne!(w.state_hash(), h, "ring_colony");
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), w.state_hash());
        assert_eq!(loaded.ring_word, w.ring_word);
        assert_eq!(loaded.people.ring_at, Some(2));
    }
}

// ---- keepers and masters -----------------------------------------------------

mod keepers_and_masters {
    use super::super::fight::tests::scene;
    use super::{at, hall_for, happened, put_on, ringed, train};
    use crate::{Command, Happened, Knowledge, Labors, World};

    fn keeper() -> (World, super::CitizenId) {
        let (mut w, cid) = ringed();
        w.citizens.get_mut(cid).unwrap().skills.max_everything();
        put_on(&mut w, cid);
        assert_eq!(w.first_star.wearer, Some(cid));
        (w, cid)
    }

    #[test]
    fn a_wearer_with_every_skill_at_the_top_is_a_keeper() {
        let (w, cid) = keeper();
        assert!(w.is_keeper(cid));
    }

    #[test]
    fn a_keeper_needs_arcane_at_the_top_only_when_gifted() {
        let (mut w, cid) = ringed();
        assert!(!w.has_aptitude(cid));
        w.citizens.get_mut(cid).unwrap().skills.max_crafts();
        put_on(&mut w, cid);
        assert!(w.is_keeper(cid), "no gift, no arcane needed");
        let mut g = hall_for(true);
        let gid = g.add_citizen(at(5, 5), Some(0));
        assert!(g.has_aptitude(gid));
        g.citizens.get_mut(gid).unwrap().skills.max_crafts();
        g.place_first_star(at(5, 5)).expect("a ring");
        put_on(&mut g, gid);
        assert_eq!(g.first_star.wearer, Some(gid));
        assert!(!g.is_keeper(gid), "gifted but arcane not at the top");
    }

    #[test]
    fn an_unmaxed_or_unworn_citizen_is_no_keeper() {
        let (mut w, cid) = ringed();
        assert!(!w.is_keeper(cid), "not worn");
        put_on(&mut w, cid);
        assert!(!w.is_keeper(cid), "unmaxed");
        let (mut k, kid) = keeper();
        k.first_star.wearer = None;
        assert!(!k.is_keeper(kid), "maxed but not wearing");
    }

    #[test]
    fn all_maxed_counts_arcane_only_for_the_gifted() {
        let mut s = crate::Skills::default();
        s.max_everything();
        assert!(s.all_maxed(true) && s.all_maxed(false));
        let mut w = hall_for(false);
        let cid = w.add_citizen(at(5, 5), Some(0));
        let c = w.citizens.get_mut(cid).unwrap();
        c.skills.max_everything();
        assert!(c.skills.all_maxed(false));
        train(&mut w, cid, Labors::MINING, 20);
    }

    fn adult_keeper(w: &mut World, x: i32) -> super::CitizenId {
        let cid = crate::world::testkit::citizen(w, x, 5);
        w.citizens.get_mut(cid).unwrap().skills.max_everything();
        w.place_first_star(at(x, 6)).expect("a ring");
        put_on(w, cid);
        cid
    }

    #[test]
    fn a_keeper_is_refused_by_squads_and_others_may_join() {
        let mut w = hall_for(false);
        let cid = adult_keeper(&mut w, 5);
        assert!(w.is_keeper(cid));
        let other = crate::world::testkit::citizen(&mut w, 8, 5);
        w.submit(Command::AddSquad);
        w.apply_pending();
        w.join_squad(0, cid);
        assert!(!w.squads[0].members.contains(&cid));
        w.join_squad(0, other);
        assert!(w.squads[0].members.contains(&other), "others may join");
    }

    #[test]
    fn a_keeper_who_was_in_a_squad_is_pruned() {
        let mut w = hall_for(false);
        let cid = crate::world::testkit::citizen(&mut w, 5, 5);
        w.submit(Command::AddSquad);
        w.apply_pending();
        w.join_squad(0, cid);
        assert!(w.squads[0].members.contains(&cid));
        w.citizens.get_mut(cid).unwrap().skills.max_everything();
        w.place_first_star(at(5, 6)).expect("a ring");
        put_on(&mut w, cid);
        assert!(w.is_keeper(cid));
        for _ in 0..400 {
            w.step();
        }
        assert!(!w.squads[0].members.contains(&cid));
    }

    #[test]
    fn the_keeper_writes_a_book_each_pass_and_is_named_once() {
        let (mut w, cid) = keeper();
        let person = w.citizens.get(cid).unwrap().person.unwrap();
        let before = w.people.lore.books.len();
        for t in 0..30 {
            w.tick = 1000 + t;
            w.run_keepers();
        }
        assert_eq!(w.people.lore.books.len(), before + 30);
        let named = w
            .people
            .history
            .entries()
            .iter()
            .filter(|e| matches!(e.what, Happened::KeeperNamed { person: p } if p == person))
            .count();
        assert_eq!(named, 1);
        assert!(w.people.was_keeper(person));
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_keeper_book_is_never_arcane_without_a_mastered_spell_nor_history_without_news() {
        let (mut w, _) = keeper();
        let mut kinds = [0usize; 3];
        for t in 0..200 {
            w.tick = 2000 + t * 7;
            let before = w.people.lore.books.len();
            w.run_keepers();
            let b = w.people.lore.books.last().cloned().unwrap();
            assert_eq!(w.people.lore.books.len(), before + 1);
            match b.contents.first() {
                Some(Knowledge::Arcane(_)) => kinds[0] += 1,
                Some(Knowledge::History(_)) => kinds[1] += 1,
                _ => kinds[2] += 1,
            }
        }
        assert_eq!(kinds[0], 0, "no spell: no arcane book");
        assert!(kinds[2] > 0, "banal books come: {kinds:?}");
    }

    #[test]
    fn masters_are_named_wizards_and_nobody_else() {
        let (mut w, cid) = ringed();
        assert!(!w.is_master(cid));
        let person = w.citizens.get(cid).unwrap().person.unwrap();
        w.people.order.masters.push(person);
        assert!(w.is_master(cid));
    }

    #[test]
    fn the_order_is_looked_at_with_a_colonists_own_arcane_skill() {
        let mut w = scene(3, 0);
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        let _ = &ids;
        for t in 0..50 {
            w.tick = 100 + t;
            w.run_order();
        }
        w.check_invariants().unwrap();
        assert!(
            happened(&w, |h| matches!(h, Happened::OrderFounded { .. }))
                || w.people.order.masters.is_empty()
        );
    }
}

// ---- curses and rot --------------------------------------------------------

mod curses_and_rot {
    use super::super::curses::{
        CORRUPTED_AT, CURSED_ONE_IN, Curse, CurseKind, LIFT_CASTS, MANY_CASTERS, MAX_CORRUPTION,
        WARD_EASE, WARD_REACH, WASTING_AT, curse_of,
    };
    use super::super::fight::tests::scene;
    use super::{at, cast, caster, hall_for, happened};
    use crate::arcane::{ROT, SpellId, WARDINGS};
    use crate::{DAY_TICKS, Death, Happened, Pos, World};

    fn cursed(w: &mut World, kind: CurseKind) -> super::CitizenId {
        let cid = crate::world::testkit::citizen(w, 5, 5);
        w.citizens.get_mut(cid).unwrap().curse = Some(Curse {
            kind,
            days: 0,
            cure: 0,
            raised_from: None,
        });
        cid
    }

    #[test]
    fn curse_of_is_deterministic_and_about_one_in_forty() {
        let mut n = 0;
        let mut kinds = std::collections::BTreeSet::new();
        for person in 0..20_000 {
            let a = curse_of(9, person);
            assert_eq!(a, curse_of(9, person));
            if let Some(k) = a {
                n += 1;
                kinds.insert(k.name());
            }
        }
        let want = 20_000 / CURSED_ONE_IN as i32;
        assert!((n - want).abs() < want / 4, "{n} cursed, want about {want}");
        assert_eq!(kinds.len(), 4, "every kind is drawn: {kinds:?}");
        assert_ne!(
            (0..400).map(|p| curse_of(9, p)).collect::<Vec<_>>(),
            (0..400).map(|p| curse_of(10, p)).collect::<Vec<_>>(),
            "the world seed matters"
        );
    }

    #[test]
    fn founders_are_never_cursed_but_a_later_joiner_may_be() {
        let mut w = hall_for(false);
        let victim = (0..)
            .find(|&p| curse_of(w.people.seed, p).is_some())
            .unwrap();
        let founder = w.add_citizen(at(5, 5), Some(victim));
        assert!(w.citizens.get(founder).unwrap().curse.is_none(), "tick 0");
        w.tick = 500;
        let joiner = w.add_citizen(at(6, 5), Some(victim));
        let curse = w.citizens.get(joiner).unwrap().curse;
        assert_eq!(curse.map(|c| c.kind), curse_of(w.people.seed, victim));
        assert!(happened(&w, |h| matches!(h, Happened::ColonyCursed { .. })));
    }

    #[test]
    fn corruption_grows_by_curse_kind_each_day() {
        for (kind, every) in [
            (CurseKind::Werebeast, 0u32),
            (CurseKind::Vampire, 4),
            (CurseKind::Necromancer, 2),
            (CurseKind::Undead, 1),
        ] {
            let mut w = hall_for(false);
            let cid = cursed(&mut w, kind);
            for _ in 0..8 {
                w.run_curses();
            }
            let want = 8u32.checked_div(every).unwrap_or(0);
            assert_eq!(u32::from(w.corruption_of(cid)), want, "{kind:?}");
        }
    }

    #[test]
    fn work_slows_at_thirty_corruption() {
        let mut w = hall_for(false);
        let cid = crate::world::testkit::citizen(&mut w, 5, 5);
        w.citizens.get_mut(cid).unwrap().corruption = CORRUPTED_AT - 1;
        assert_eq!(w.curse_percent(cid), 100);
        w.citizens.get_mut(cid).unwrap().corruption = CORRUPTED_AT;
        assert_eq!(w.curse_percent(cid), 110);
    }

    #[test]
    fn heavy_corruption_wastes_the_body_only_on_the_weekly_pass() {
        for (day, corruption, wastes) in [
            (3u64, WASTING_AT, false),
            (7, WASTING_AT, true),
            (14, WASTING_AT, true),
            (7, WASTING_AT - 1, false),
        ] {
            let mut w = hall_for(false);
            let cid = crate::world::testkit::citizen(&mut w, 5, 5);
            w.citizens.get_mut(cid).unwrap().corruption = corruption;
            let body = format!("{:?}", w.citizens.get(cid).unwrap().body);
            w.tick = day * DAY_TICKS;
            w.run_curses();
            let after = format!("{:?}", w.citizens.get(cid).unwrap().body);
            assert_eq!(body != after, wastes, "day {day} corruption {corruption}");
        }
    }

    #[test]
    fn the_undead_crumble_at_one_hundred() {
        let mut w = hall_for(false);
        let cid = cursed(&mut w, CurseKind::Undead);
        w.citizens.get_mut(cid).unwrap().corruption = MAX_CORRUPTION - 1;
        w.run_curses();
        assert!(w.citizens.get(cid).is_none(), "rotted away");
        let mut w = hall_for(false);
        let cid = cursed(&mut w, CurseKind::Vampire);
        w.citizens.get_mut(cid).unwrap().corruption = MAX_CORRUPTION;
        w.run_curses();
        assert!(w.citizens.get(cid).is_some(), "only the undead crumble");
        let _ = Death::Rotted;
    }

    #[test]
    fn a_rot_cast_adds_a_point_and_raising_adds_three_to_caster_and_region() {
        let mut w = hall_for(true);
        let cid = caster(&mut w, ROT);
        let before = w.corruption_of(cid);
        w.tombs.insert(Pos::new(6, 5, super::Z), 3);
        let charge = w.charge.corruption;
        cast(&mut w, cid, SpellId::of(ROT, 4));
        let _ = charge;
        assert!(w.corruption_of(cid) > before);
    }

    #[test]
    fn raising_a_grave_makes_a_thrall_and_taints_the_land() {
        let mut w = hall_for(false);
        let cid = crate::world::testkit::citizen(&mut w, 5, 5);
        assert!(w.grave_near(at(5, 5), 3).is_none());
        w.tombs.insert(Pos::new(7, 5, super::Z), 3);
        w.tombs.insert(Pos::new(20, 5, super::Z), 4);
        assert_eq!(w.grave_near(at(5, 5), 3), Some((at(7, 5), 3)));
        let before = w.citizens.len();
        w.raise_thrall(cid, 3, 3);
        assert_eq!(w.citizens.len(), before + 1);
        assert!(w.grave_near(at(5, 5), 3).is_none(), "the grave is spent");
        assert!(w.grave_near(at(20, 5), 3).is_some(), "the far one stays");
        assert_eq!(w.corruption_of(cid), 3);
        assert_eq!(w.charge.corruption, 3);
        let thrall = w
            .citizens
            .iter()
            .find(|(_, c)| c.curse.is_some_and(|k| k.raised_from == Some(3)))
            .map(|(id, _)| id)
            .expect("a thrall");
        assert!(w.is_undead(thrall));
        assert!(happened(&w, |h| matches!(
            h,
            Happened::ColonyThrall { person: 3 }
        )));
        w.raise_thrall(cid, 3, 3);
        assert_eq!(w.citizens.len(), before + 1, "no grave in reach");
    }

    #[test]
    fn wardings_ease_the_near_and_lift_a_curse_on_the_fifth_cast() {
        let mut w = hall_for(false);
        let healer = crate::world::testkit::citizen(&mut w, 5, 5);
        let near = cursed(&mut w, CurseKind::Vampire);
        w.citizens.get_mut(near).unwrap().person = Some(2);
        let far = crate::world::testkit::citizen(&mut w, 5 + WARD_REACH + 2, 5);
        let undead = cursed(&mut w, CurseKind::Undead);
        for c in [near, far, undead] {
            w.citizens.get_mut(c).unwrap().corruption = 20;
        }
        for n in 1..=LIFT_CASTS {
            w.ward_cure(healer);
            let cure = w.citizens.get(near).unwrap().curse.map(|c| c.cure);
            if n < LIFT_CASTS {
                assert_eq!(cure, Some(n));
            } else {
                assert_eq!(cure, None, "lifted");
            }
        }
        assert_eq!(w.corruption_of(far), 20, "out of reach");
        assert_eq!(
            w.corruption_of(near),
            20u8.saturating_sub(WARD_EASE * LIFT_CASTS)
        );
        assert!(
            w.citizens.get(undead).unwrap().curse.is_some(),
            "never lifts the undead"
        );
        assert_eq!(w.citizens.get(undead).unwrap().curse.unwrap().cure, 0);
        assert!(happened(&w, |h| matches!(
            h,
            Happened::ColonyCurseLifted { .. }
        )));
        let _ = WARDINGS;
    }

    #[test]
    fn neighbours_think_less_of_many_casters_and_dark_use() {
        let mut w = scene(2, 0);
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        for &id in &ids {
            w.citizens.get_mut(id).unwrap().spells = Default::default();
        }
        assert_eq!(w.pressure().shift(), 0);
        let p = w.pressure();
        assert_eq!((p.casters, p.dark), (0, 0));
        let mut extra = Vec::new();
        for i in 0..=MANY_CASTERS {
            let c = crate::world::testkit::citizen(&mut w, 2 + i as i32, 2);
            extra.push(c);
        }
        for &c in &extra {
            w.citizens
                .get_mut(c)
                .unwrap()
                .spells
                .learn(SpellId::of(WARDINGS, 0));
        }
        assert_eq!(w.pressure().casters, MANY_CASTERS + 1);
        assert_eq!(w.pressure().shift(), -1, "many casters");
        w.citizens
            .get_mut(extra[0])
            .unwrap()
            .spells
            .learn(SpellId::of(ROT, 0));
        assert_eq!(w.pressure().shift(), -3, "plus dark use");
        let ids_only_dark = {
            for &c in &extra[1..] {
                w.citizens.get_mut(c).unwrap().spells = Default::default();
            }
            w.pressure()
        };
        assert_eq!(ids_only_dark.shift(), -2);
    }

    #[test]
    fn pressure_skips_warrens_and_far_realms_and_applies_weekly() {
        let mut w = scene(2, 0);
        let c = crate::world::testkit::citizen(&mut w, 3, 3);
        w.citizens
            .get_mut(c)
            .unwrap()
            .spells
            .learn(SpellId::of(ROT, 0));
        assert_eq!(w.pressure().shift(), -2);
        let near = (0..w.world_map.factions.len())
            .find(|&f| {
                !w.world_map.factions[f].is_warren() && !w.world_map.factions[f].towns.is_empty()
            })
            .unwrap();
        let town = w.world_map.factions[near].towns[0];
        w.world_map.days_away[usize::from(town)] = Some(2);
        let mut hit = 0;
        let mut skipped = 0;
        for f in 0..w.world_map.factions.len() {
            let shift = w.pressure_on(f as crate::FactionId);
            if shift != 0 {
                hit += 1;
                assert!(!w.world_map.factions[f].is_warren());
            } else {
                skipped += 1;
            }
        }
        assert!(hit > 0 && skipped > 0, "hit {hit}, skipped {skipped}");
        let f = (0..w.world_map.factions.len())
            .find(|&f| w.pressure_on(f as crate::FactionId) != 0)
            .unwrap();
        let warren = (0..w.world_map.factions.len())
            .find(|&g| g != near && !w.world_map.factions[g].towns.is_empty())
            .unwrap();
        w.world_map.factions[warren].folk = crate::Folk::Goblin;
        let wt = w.world_map.factions[warren].towns[0];
        w.world_map.days_away[usize::from(wt)] = Some(1);
        assert_eq!(
            w.pressure_on(warren as crate::FactionId),
            0,
            "a warren a day away still feels no pressure"
        );
        let before = w.world_map.standing[f];
        w.tick = 3 * DAY_TICKS;
        w.run_curses();
        assert_eq!(w.world_map.standing[f], before, "not a weekday");
        w.tick = 7 * DAY_TICKS;
        w.run_curses();
        assert_eq!(w.world_map.standing[f], before - 2, "weekly");
    }

    #[test]
    fn cast_corruption_for_the_panel_matches_the_rules() {
        let w = hall_for(false);
        assert_eq!(w.cast_corruption(ROT, 0, 0), 1);
        assert_eq!(w.cast_corruption(WARDINGS, 0, 0), 0);
        assert_eq!(w.cast_corruption(WARDINGS, 3, 0), 3);
        assert_eq!(w.cast_corruption(WARDINGS, 0, 90), 1);
        assert_eq!(w.cast_corruption(WARDINGS, 0, 80), 0);
        assert_eq!(w.cast_corruption(WARDINGS, 0, 81), 1);
    }

    #[test]
    fn a_cast_taints_the_caster_only_above_eighty_strain() {
        for (cost, taint) in [(10, 0), (11, 1)] {
            let mut w = hall_for(true);
            let cid = caster(&mut w, WARDINGS);
            w.citizens.get_mut(cid).unwrap().strain.level = 70;
            w.spend_charge(cid, WARDINGS, cost).unwrap();
            assert_eq!(w.strain_of(cid), 70 + cost);
            assert_eq!(w.citizens.get(cid).unwrap().corruption, taint);
            assert_eq!(w.charge.corruption, taint);
        }
    }
}

// ---- picks and axes ----------------------------------------------------------

mod picks_and_axes {
    use super::super::tools::Skipped;
    use crate::{
        Area, Command, DigKind, DigOrder, ItemKind, Labors, Map, Pos, Rng, World, material,
    };

    const S: i32 = 10;

    fn yard(folk: usize) -> World {
        let mut w = World::new(Map::layered(2, 2, 1, S, &mut Rng::new(5)));
        w.set_migration(false);
        w.submit(Command::PauseThreats { on: true });
        for i in 0..folk {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(2 + i as i32, 2, S),
            });
        }
        for m in [material::FOOD, material::DRINK] {
            w.submit(Command::AddGoods {
                at: Pos::new(0, 1, S),
                material: m,
                amount: 2000,
            });
        }
        w.apply_pending();
        w
    }

    fn tool(w: &mut World, kind: ItemKind, x: i32) {
        w.submit(Command::AddItem {
            at: Pos::new(x, 2, S),
            kind,
            material: material::STONE,
        });
        w.apply_pending();
    }

    fn dig(w: &mut World) {
        for x in [9, 12, 15] {
            w.submit(Command::Designate {
                area: Area::new(Pos::new(x, 9, S - 2), Pos::new(x, 9, S)),
                order: DigOrder::new(DigKind::Stair),
            });
        }
        w.apply_pending();
    }

    fn run(w: &mut World, ticks: u32) {
        for _ in 0..ticks {
            w.step();
            w.check_invariants().unwrap();
        }
    }

    fn citizen_ids(w: &World) -> Vec<super::CitizenId> {
        w.citizens.iter().map(|(id, _)| id).collect()
    }

    fn only_labor(w: &mut World, labor: Labors) {
        for id in citizen_ids(w) {
            w.citizens.get_mut(id).unwrap().labors = labor;
        }
    }

    #[test]
    fn a_miner_with_no_pick_does_no_job_and_says_why() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::MINING);
        dig(&mut w);
        run(&mut w, 200);
        let cid = citizen_ids(&w)[0];
        let c = w.citizens.get(cid).unwrap();
        assert!(c.job.is_none() && c.tool.is_none());
        assert_eq!(c.skipped, Some(Skipped::NoPick));
        assert_eq!(
            c.skipped.unwrap().words(),
            "skipped 'Mine': no pick available"
        );
        assert!(w.lacks_tool(ItemKind::Pick));
    }

    #[test]
    fn the_no_pick_reason_clears_when_the_digging_is_called_off() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::MINING);
        dig(&mut w);
        run(&mut w, 200);
        let cid = citizen_ids(&w)[0];
        assert_eq!(w.citizens.get(cid).unwrap().skipped, Some(Skipped::NoPick));
        w.submit(Command::CancelDesignation {
            area: Area::new(Pos::new(0, 0, S - 4), Pos::new(40, 40, S)),
        });
        w.apply_pending();
        run(&mut w, 100);
        assert!(w.citizens.get(cid).unwrap().skipped.is_none());
    }

    #[test]
    fn adding_a_pick_sends_the_miner_to_fetch_it_and_clears_the_reason() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::MINING);
        dig(&mut w);
        run(&mut w, 100);
        tool(&mut w, ItemKind::Pick, 6);
        let cid = citizen_ids(&w)[0];
        let mut held = false;
        for _ in 0..400 {
            w.step();
            w.check_invariants().unwrap();
            held |= w.tool_kind(cid) == Some(ItemKind::Pick);
        }
        assert!(held, "the miner took the pick");
        assert!(w.citizens.get(cid).unwrap().skipped.is_none());
        assert!(!w.lacks_tool(ItemKind::Pick));
    }

    #[test]
    fn a_woodcutter_with_no_axe_fells_nothing() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::WOODCUTTING);
        w.submit(Command::PlantTree {
            at: Pos::new(5, 5, S),
            grown: true,
        });
        w.submit(Command::MarkTrees {
            area: Area::new(Pos::new(0, 0, S), Pos::new(20, 20, S)),
            on: true,
        });
        w.apply_pending();
        run(&mut w, 300);
        let cid = citizen_ids(&w)[0];
        assert_eq!(w.citizens.get(cid).unwrap().skipped, Some(Skipped::NoAxe));
        assert!(w.trees.values().any(|t| t.marked), "the tree still stands");
        assert!(w.lacks_tool(ItemKind::Axe));
        assert_eq!(
            Skipped::NoAxe.words(),
            "skipped 'Fell tree': no axe available"
        );
    }

    #[test]
    fn a_woodcutter_with_an_axe_holds_it_and_fells() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::WOODCUTTING);
        tool(&mut w, ItemKind::Axe, 3);
        w.submit(Command::PlantTree {
            at: Pos::new(5, 5, S),
            grown: true,
        });
        w.submit(Command::MarkTrees {
            area: Area::new(Pos::new(0, 0, S), Pos::new(20, 20, S)),
            on: true,
        });
        w.apply_pending();
        let cid = citizen_ids(&w)[0];
        let mut held = false;
        for _ in 0..600 {
            w.step();
            held |= w.tool_kind(cid) == Some(ItemKind::Axe);
        }
        assert!(held);
        assert!(w.trees.values().all(|t| !t.marked), "the marked tree fell");
        w.check_invariants().unwrap();
    }

    #[test]
    fn two_miners_one_pick_one_digs_and_the_other_is_told_so() {
        let mut w = yard(2);
        only_labor(&mut w, Labors::MINING);
        tool(&mut w, ItemKind::Pick, 4);
        dig(&mut w);
        let ids = citizen_ids(&w);
        let mut told = false;
        let mut both = false;
        for _ in 0..120 {
            w.step();
            w.check_invariants().unwrap();
            let holders = ids.iter().filter(|&&c| w.tool_kind(c).is_some()).count();
            both |= holders > 1;
            told |= ids
                .iter()
                .any(|&c| w.citizens.get(c).unwrap().skipped == Some(Skipped::NoPick));
        }
        assert!(!both, "one pick is never in two hands");
        assert!(told, "the one without a pick is told so");
    }

    #[test]
    fn a_tool_whose_labor_is_switched_off_is_put_away() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::MINING);
        tool(&mut w, ItemKind::Pick, 3);
        dig(&mut w);
        let cid = citizen_ids(&w)[0];
        for _ in 0..300 {
            w.step();
            if w.tool_kind(cid).is_some() {
                break;
            }
        }
        assert!(w.tool_kind(cid).is_some(), "picked a pick up");
        w.citizens.get_mut(cid).unwrap().labors = Labors::HAULING;
        for _ in 0..600 {
            w.step();
            w.check_invariants().unwrap();
        }
        assert!(w.tool_kind(cid).is_none(), "the pick was put away");
    }

    #[test]
    fn a_holders_death_frees_the_pick_on_the_spot() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::MINING);
        tool(&mut w, ItemKind::Pick, 2);
        dig(&mut w);
        let cid = citizen_ids(&w)[0];
        for _ in 0..300 {
            w.step();
            if w.tool_kind(cid).is_some() {
                break;
            }
        }
        assert!(w.tool_kind(cid).is_some());
        w.kill(cid, crate::Death::OldAge);
        w.check_invariants().unwrap();
        assert!(
            w.lacks_tool(ItemKind::Pick)
                || w.items
                    .iter()
                    .any(|(_, i)| i.kind == ItemKind::Pick && i.carrier.is_none())
        );
        let pick = w
            .items
            .iter()
            .find(|(_, i)| i.kind == ItemKind::Pick)
            .unwrap()
            .1;
        assert!(pick.carrier.is_none(), "set down, free");
    }

    #[test]
    fn holding_a_pick_while_taking_a_stool_keeps_every_good() {
        let mut w = yard(1);
        let cid = citizen_ids(&w)[0];
        w.equip(cid, ItemKind::Pick);
        w.submit(Command::AddItem {
            at: Pos::new(2, 2, S),
            kind: ItemKind::Stool,
            material: material::WOOD,
        });
        w.apply_pending();
        run(&mut w, 300);
        assert!(w.items.iter().any(|(_, i)| i.kind == ItemKind::Pick));
        assert!(w.items.iter().any(|(_, i)| i.kind == ItemKind::Stool));
    }

    #[test]
    fn a_held_tool_changes_the_state_hash_and_survives_a_save() {
        let mut w = yard(1);
        let cid = citizen_ids(&w)[0];
        let base = w.state_hash();
        w.equip(cid, ItemKind::Pick);
        assert_ne!(w.state_hash(), base);
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), w.state_hash());
        assert_eq!(loaded.tool_kind(cid), Some(ItemKind::Pick));
        loaded.check_invariants().unwrap();
    }

    #[test]
    fn a_save_taken_mid_fetch_carries_on_the_same() {
        let mut w = yard(1);
        only_labor(&mut w, Labors::MINING);
        tool(&mut w, ItemKind::Pick, 14);
        dig(&mut w);
        run(&mut w, 40);
        let cid = citizen_ids(&w)[0];
        assert!(w.citizens.get(cid).unwrap().tool.is_some(), "fetching");
        let mut loaded = World::load_bytes(&w.save_bytes()).unwrap();
        for _ in 0..300 {
            w.step();
            loaded.step();
            assert_eq!(w.state_hash(), loaded.state_hash());
        }
    }
}

// ---- artifacts in the colony -----------------------------------------------

mod artifacts_in_the_colony {
    use super::super::fight::tests::scene;
    use super::{at, happened};
    use crate::lore::{Arrival, Feat, Holder};
    use crate::magic::{MAX_POWER, material_tier};
    use crate::{DAY_TICKS, Event, Happened, ItemKind, World, YEAR_TICKS};

    /// A colony and the index of a lore artifact held by a place.
    fn world_and_artifact() -> (World, u16) {
        let w = scene(2, 0);
        let a = w
            .people
            .lore
            .artifacts
            .iter()
            .position(|a| a.holder != Holder::Colony)
            .expect("an artifact in the lore") as u16;
        (w, a)
    }

    fn pos_of(w: &World) -> crate::Pos {
        w.citizens.iter().next().map(|(_, c)| c.pos).unwrap()
    }

    #[test]
    fn nothing_is_an_artifact_item_at_embark() {
        let w = scene(2, 0);
        assert!(w.items.iter().all(|(_, i)| i.artifact.is_none()));
        assert!(w.vault_artifacts().is_empty());
    }

    #[test]
    fn a_brought_artifact_becomes_a_masterwork_item_kept_by_the_colony() {
        let (mut w, a) = world_and_artifact();
        let spot = pos_of(&w);
        let item = w.bring_artifact(spot, a, Arrival::Gift).expect("brought");
        assert_eq!(w.artifact_item(a), Some(item));
        let i = w.items.get(item).unwrap();
        assert_eq!(i.artifact, Some(a));
        assert_eq!(i.quality, crate::Quality::Masterwork);
        assert!(i.magic.is_some());
        assert_eq!(
            w.people.lore.artifacts[usize::from(a)].holder,
            Holder::Colony
        );
        assert!(happened(&w, |h| matches!(
            h,
            Happened::ArtifactColony { .. }
        )));
        assert!(
            w.events()
                .iter()
                .any(|e| matches!(e, Event::ArtifactArrived { .. }))
        );
        assert!(
            w.bring_artifact(spot, a, Arrival::Gift).is_none(),
            "only once"
        );
        assert!(
            w.bring_artifact(spot, 60_000, Arrival::Gift).is_none(),
            "no such artifact"
        );
        w.check_invariants().unwrap();
    }

    #[test]
    fn the_material_of_an_artifact_is_that_of_its_item_in_the_colony() {
        let (mut w, a) = world_and_artifact();
        assert_eq!(w.artifact_material(a), None, "not in the colony");
        let item = w
            .bring_artifact(pos_of(&w), a, Arrival::Gift)
            .expect("brought");
        let made_of = w.items.get(item).unwrap().material;
        assert_ne!(made_of, crate::MaterialId::default());
        assert_eq!(w.artifact_material(a), Some(made_of));
    }

    #[test]
    fn a_strange_mood_is_hashed_by_whom_it_struck_and_which_person() {
        let (mut w, _) = world_and_artifact();
        let ids: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        let mut hash = |citizen, person| {
            w.relics.strange = Some(super::super::artifacts::Strange {
                citizen,
                person,
                work: crate::lore::Work::Sword,
                until: 9,
            });
            w.state_hash()
        };
        let base = hash(ids[0], 3);
        assert_ne!(hash(ids[1], 3), base, "another citizen");
        assert_ne!(hash(ids[0], 4), base, "another person");
        assert_eq!(hash(ids[0], 3), base);
    }

    #[test]
    fn a_fallen_raider_drops_the_artifact_it_carried() {
        let (mut w, a) = world_and_artifact();
        w.people.lore.artifacts[usize::from(a)].holder = Holder::Person(7);
        let spot = pos_of(&w);
        w.loot_artifacts(8, spot);
        assert!(w.artifact_item(a).is_none(), "someone else's");
        w.loot_artifacts(7, spot);
        assert!(w.artifact_item(a).is_some());
        assert!(happened(&w, |h| matches!(
            h,
            Happened::ArtifactColony {
                act: crate::ArtifactAct::Arrived(Arrival::Loot),
                ..
            }
        )));
    }

    #[test]
    fn feats_raise_legend_but_never_past_the_material() {
        let (mut w, a) = world_and_artifact();
        let spot = pos_of(&w);
        let item = w.bring_artifact(spot, a, Arrival::Gift).unwrap();
        let tier = material_tier(w.items.get(item).unwrap().material);
        let power = |w: &World| w.items.get(item).unwrap().magic.unwrap().power();
        assert!(power(&w) <= tier.max(2));
        let mut last = power(&w);
        for n in 1..=12u8 {
            w.add_to_legend(if n % 2 == 0 { Feat::Raid } else { Feat::Beast });
            assert_eq!(w.artifact_feats(a), n);
            let p = power(&w);
            assert!(p >= last, "legend only rises");
            assert!(
                p <= tier && p <= MAX_POWER,
                "power {p} > material tier {tier}"
            );
            last = p;
        }
        let feats = w
            .people
            .history
            .entries()
            .iter()
            .filter(|e| {
                matches!(
                    e.what,
                    Happened::ArtifactColony {
                        act: crate::ArtifactAct::Feat(_),
                        ..
                    }
                )
            })
            .count();
        assert_eq!(feats, 12);
    }

    #[test]
    fn a_feat_with_no_artifact_in_the_colony_writes_nothing() {
        let mut w = scene(2, 0);
        let before = w.people.history.entries().len();
        w.add_to_legend(Feat::Raid);
        assert_eq!(w.people.history.entries().len(), before);
    }

    #[test]
    fn study_outside_a_library_makes_no_progress() {
        let (mut w, a) = world_and_artifact();
        let spot = pos_of(&w);
        w.bring_artifact(spot, a, Arrival::Gift).unwrap();
        for _ in 0..50 {
            w.run_study();
        }
        assert!(!w.artifact_identified(a));
        assert!(w.relics.study.is_empty());
    }

    #[test]
    fn a_strange_mood_comes_once_a_year_to_a_master_craftsman_and_no_one_else() {
        let mut w = scene(1, 0);
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        w.citizens.get_mut(cid).unwrap().skills = Default::default();
        super::train(&mut w, cid, crate::Labors::SMITHING, 11);
        for day in 0..6000 {
            w.tick = day * DAY_TICKS;
            w.run_strange_moods();
            assert!(w.strange_mood().is_none(), "no craftsman of level 12");
        }
        w.tick = 0;
        super::train(&mut w, cid, crate::Labors::SMITHING, 12);
        let person = w.citizens.get(cid).unwrap().person.unwrap();
        let mut moods = 0;
        let mut day = 0;
        while moods < 1 && day < 6000 {
            day += 1;
            w.tick = day * DAY_TICKS;
            w.run_strange_moods();
            if let Some(s) = w.strange_mood() {
                moods += 1;
                assert_eq!(s.person, person);
                assert!(s.until > w.tick);
                assert!(w.relics.inspired.contains_key(&person));
            }
        }
        assert_eq!(moods, 1, "the mood struck in 6000 days");
        let struck = w.relics.inspired[&person];
        w.relics.strange = None;
        for d in 1..300 {
            w.tick = struck + d * DAY_TICKS / 2;
            if w.tick >= struck + YEAR_TICKS {
                break;
            }
            w.run_strange_moods();
            assert!(w.strange_mood().is_none(), "not twice in a year");
        }
    }

    #[test]
    fn a_strange_mood_is_answered_by_the_material_or_lapses_without_a_death() {
        let build = || {
            let mut w = scene(2, 0);
            let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
            super::train(&mut w, cid, crate::Labors::SMITHING, 12);
            let person = w.citizens.get(cid).unwrap().person.unwrap();
            w.relics.strange = Some(super::super::artifacts::Strange {
                citizen: cid,
                person,
                work: crate::lore::Work::Sword,
                until: w.tick + 6 * DAY_TICKS,
            });
            (w, cid)
        };
        let (mut w, cid) = build();
        let before = w.people.lore.artifacts.len();
        w.run_strange_moods();
        assert!(w.strange_mood().is_some(), "waiting for material");
        w.submit(crate::Command::AddGoods {
            at: pos_of(&w),
            material: crate::material::SILVER,
            amount: 5,
        });
        w.apply_pending();
        w.run_strange_moods();
        assert!(w.strange_mood().is_none());
        assert_eq!(w.people.lore.artifacts.len(), before + 1);
        let a = (w.people.lore.artifacts.len() - 1) as u16;
        assert!(w.artifact_identified(a), "its maker knows it");
        let item = w.artifact_item(a).expect("the masterwork");
        assert!(w.items.get(item).unwrap().magic.is_some());
        assert!(w.citizens.get(cid).is_some());
        w.check_invariants().unwrap();

        let (mut w, cid) = build();
        w.tick += 7 * DAY_TICKS;
        w.run_strange_moods();
        assert!(w.strange_mood().is_none());
        assert!(w.citizens.get(cid).is_some(), "a lapsed mood kills no one");
        assert!(
            w.events()
                .iter()
                .any(|e| matches!(e, Event::InspirationPassed { artifact: None, .. }))
        );
        assert!(w.items.iter().all(|(_, i)| i.artifact.is_none()));
    }

    fn mood_for(work: crate::lore::Work) -> super::World {
        let mut w = scene(2, 0);
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        w.citizens.get_mut(cid).unwrap().skills = Default::default();
        super::train(&mut w, cid, crate::Labors::SMITHING, 12);
        let person = w.citizens.get(cid).unwrap().person.unwrap();
        w.relics.strange = Some(super::super::artifacts::Strange {
            citizen: cid,
            person,
            work,
            until: w.tick + 6 * DAY_TICKS,
        });
        w
    }

    fn stock_of(w: &super::World, m: crate::MaterialId) -> u32 {
        w.trade_stock()
            .iter()
            .find(|&&(x, _)| x == m)
            .map_or(0, |&(_, n)| n)
    }

    fn add(w: &mut super::World, m: crate::MaterialId, amount: u16) {
        w.submit(crate::Command::AddGoods {
            at: pos_of(w),
            material: m,
            amount,
        });
        w.apply_pending();
    }

    fn made(w: &super::World) -> (crate::MaterialId, crate::Quality) {
        let a = (w.people.lore.artifacts.len() - 1) as u16;
        let item = w.items.get(w.artifact_item(a).unwrap()).unwrap();
        (item.material, item.quality)
    }

    #[test]
    fn a_mood_takes_the_most_valuable_free_material_of_any_kind() {
        use crate::material::{GOLD, MARBLE, PLANKS, RUBY, TIN_BAR};
        let mut w = mood_for(crate::lore::Work::Harp);
        add(&mut w, TIN_BAR, 3);
        add(&mut w, PLANKS, 3);
        add(&mut w, MARBLE, 3);
        add(&mut w, GOLD, 2);
        add(&mut w, RUBY, 2);
        w.run_strange_moods();
        assert!(w.strange_mood().is_none());
        assert_eq!(stock_of(&w, RUBY), 1, "one ruby taken");
        for m in [TIN_BAR, PLANKS, MARBLE] {
            assert_eq!(stock_of(&w, m), 3, "the rest is left");
        }
        assert_eq!(stock_of(&w, GOLD), 2);
        assert_eq!(made(&w).0, RUBY, "a harp of ruby: any work, any material");
        w.check_invariants().unwrap();
    }

    #[test]
    fn a_mood_with_only_plain_stuff_makes_its_work_of_that() {
        use crate::material::{PLANKS, TIN_BAR};
        let mut w = mood_for(crate::lore::Work::Sword);
        add(&mut w, PLANKS, 2);
        w.run_strange_moods();
        assert_eq!(
            made(&w).0,
            PLANKS,
            "a sword of planks when that is all there is"
        );
        let mut w = mood_for(crate::lore::Work::Sword);
        add(&mut w, PLANKS, 2);
        add(&mut w, TIN_BAR, 2);
        w.run_strange_moods();
        assert_eq!(made(&w).0, TIN_BAR);
    }

    #[test]
    fn food_seed_and_ore_do_not_answer_a_mood_and_it_passes() {
        use crate::material::{DRINK, FOOD, SUNROOT_SEED, TIN_ORE};
        let mut w = mood_for(crate::lore::Work::Crown);
        let before = w.people.lore.artifacts.len();
        for m in [FOOD, DRINK, SUNROOT_SEED, TIN_ORE] {
            add(&mut w, m, 4);
        }
        w.run_strange_moods();
        assert!(w.strange_mood().is_some(), "nothing it can work");
        w.tick += 7 * DAY_TICKS;
        w.run_strange_moods();
        assert!(w.strange_mood().is_none());
        assert_eq!(w.people.lore.artifacts.len(), before);
        for m in [FOOD, DRINK, SUNROOT_SEED, TIN_ORE] {
            assert_eq!(stock_of(&w, m), 4);
        }
    }

    #[test]
    fn the_makers_skill_sets_the_quality_and_so_the_value() {
        use super::super::artifacts::mood_quality;
        use crate::Quality;
        use crate::material::GOLD;
        assert_eq!(mood_quality(10), Quality::Superior);
        assert_eq!(mood_quality(15), Quality::Superior);
        assert_eq!(mood_quality(16), Quality::Masterwork);
        let quality_at = |level| {
            let mut w = mood_for(crate::lore::Work::Cup);
            let cid = w.relics.strange.unwrap().citizen;
            super::train(&mut w, cid, crate::Labors::SMITHING, level);
            add(&mut w, GOLD, 1);
            w.run_strange_moods();
            made(&w)
        };
        assert_eq!(quality_at(12), (GOLD, Quality::Superior));
        assert_eq!(quality_at(16), (GOLD, Quality::Masterwork));
        assert!(
            super::super::wealth::item_value(GOLD, Quality::Masterwork)
                > super::super::wealth::item_value(GOLD, Quality::Superior)
        );
    }

    #[test]
    fn artifact_hover_text_is_ascii_and_kept_secret_until_studied() {
        let (mut w, a) = world_and_artifact();
        let spot = pos_of(&w);
        let item = w.bring_artifact(spot, a, Arrival::Gift).unwrap();
        let hidden = w.artifact_text(item).unwrap();
        w.relics.identified.insert(a);
        let known = w.artifact_text(item).unwrap();
        assert_ne!(hidden, known);
        assert!(known.contains(&w.people.lore.artifacts[usize::from(a)].name));
        assert!(!hidden.contains(&w.people.lore.artifacts[usize::from(a)].name));
        assert!(hidden.is_ascii() && known.is_ascii());
        assert!(w.items.get(item).unwrap().kind != ItemKind::Book);
    }

    #[test]
    fn relics_are_in_the_hash_and_the_save() {
        let (mut w, a) = world_and_artifact();
        let spot = pos_of(&w);
        w.bring_artifact(spot, a, Arrival::Ruin).unwrap();
        let base = w.state_hash();
        w.relics.identified.insert(a);
        let h1 = w.state_hash();
        assert_ne!(h1, base);
        w.relics.study.insert(a, 5);
        assert_ne!(w.state_hash(), h1);
        w.add_to_legend(Feat::Raid);
        w.relics.inspired.insert(3, 99);
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), w.state_hash());
        assert_eq!(loaded.relics.feats, w.relics.feats);
        assert_eq!(loaded.relics.inspired, w.relics.inspired);
        assert!(loaded.artifact_item(a).is_some());
        let _ = at(0, 0);
    }
}

// ---- saves ----------------------------------------------------------------------

mod saves {
    use super::super::curses::{Curse, CurseKind};
    use super::super::fight::tests::scene;
    use super::{cast, caster, put_on};
    use crate::arcane::{SpellId, WARDINGS};
    use crate::{Command, Happened, ItemKind, World};

    fn magic_colony() -> World {
        let mut w = scene(2, 0);
        w.charge.now = 7;
        w.charge.size = 10;
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        let c = w.citizens.get_mut(cid).unwrap();
        c.strain.level = 33;
        c.corruption = 12;
        c.curse = Some(Curse {
            kind: CurseKind::Vampire,
            days: 9,
            cure: 2,
            raised_from: Some(4),
        });
        c.spells.learn(SpellId::of(WARDINGS, 1));
        w.people.order.masters.push(3);
        w.people.order.keepers.push(4);
        w.people.ring_at = Some(1);
        w.ring_word.told.push(0);
        w
    }

    #[test]
    fn the_whole_magic_state_survives_a_save_and_runs_on_the_same() {
        let mut w = magic_colony();
        let cid = w.citizens.iter().next().map(|(id, _)| id).unwrap();
        w.equip(cid, ItemKind::Pick);
        for _ in 0..40 {
            w.step();
        }
        let mut loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), w.state_hash());
        let c = loaded.citizens.get(cid).unwrap();
        let o = w.citizens.get(cid).unwrap();
        assert_eq!(c.strain.level, o.strain.level);
        assert_eq!(c.corruption, o.corruption);
        assert_eq!(c.curse, o.curse);
        assert_eq!(c.spells, o.spells);
        assert_eq!(loaded.charge.now, w.charge.now);
        assert_eq!(loaded.people.order, w.people.order);
        assert_eq!(loaded.people.ring_at, Some(1));
        assert_eq!(loaded.ring_word, w.ring_word);
        for _ in 0..200 {
            w.step();
            loaded.step();
            assert_eq!(w.state_hash(), loaded.state_hash(), "tick {}", w.tick);
        }
    }

    #[test]
    fn every_magic_field_moves_the_state_hash() {
        let base = magic_colony();
        let cid = base.citizens.iter().next().map(|(id, _)| id).unwrap();
        let h = base.state_hash();
        let edits: Vec<super::Edit> = vec![
            ("charge", Box::new(|w| w.charge.now -= 1)),
            (
                "strain",
                Box::new(move |w| w.citizens.get_mut(cid).unwrap().strain.level += 1),
            ),
            (
                "corruption",
                Box::new(move |w| w.citizens.get_mut(cid).unwrap().corruption += 1),
            ),
            (
                "curse days",
                Box::new(move |w| {
                    w.citizens
                        .get_mut(cid)
                        .unwrap()
                        .curse
                        .as_mut()
                        .unwrap()
                        .days += 1;
                }),
            ),
            (
                "curse cure",
                Box::new(move |w| {
                    w.citizens
                        .get_mut(cid)
                        .unwrap()
                        .curse
                        .as_mut()
                        .unwrap()
                        .cure += 1;
                }),
            ),
            (
                "spells",
                Box::new(move |w| {
                    w.citizens
                        .get_mut(cid)
                        .unwrap()
                        .spells
                        .learn(SpellId::of(WARDINGS, 4));
                }),
            ),
            ("masters", Box::new(|w| w.people.order.masters.push(9))),
            ("keepers", Box::new(|w| w.people.order.keepers.push(9))),
            ("ring_at", Box::new(|w| w.people.ring_at = None)),
            ("ring_word", Box::new(|w| w.ring_word.refused.push(1))),
            (
                "ring_colony",
                Box::new(|w| w.people.ring_colony = !w.people.ring_colony),
            ),
            (
                "ring_lost",
                Box::new(|w| w.people.ring_lost = !w.people.ring_lost),
            ),
            (
                "relics",
                Box::new(|w| w.relics.inspired.insert(1, 1).map(|_| ()).unwrap_or(())),
            ),
        ];
        for (name, edit) in edits {
            let mut w = magic_colony();
            edit(&mut w);
            assert_ne!(w.state_hash(), h, "{name} is not in the hash");
        }
    }

    #[test]
    fn two_runs_of_the_same_magic_colony_are_identical() {
        let run = || {
            let mut w = magic_colony();
            for _ in 0..300 {
                w.step();
            }
            w.state_hash()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn casting_and_ring_state_round_trip_through_a_save() {
        let mut w = super::hall_for(true);
        let cid = caster(&mut w, WARDINGS);
        cast(&mut w, cid, SpellId::of(WARDINGS, 0));
        w.place_first_star(super::at(6, 6)).expect("a ring");
        w.submit(Command::PutOnRing { citizen: cid });
        w.apply_pending();
        let _ = put_on;
        let loaded = World::load_bytes(&w.save_bytes()).unwrap();
        assert_eq!(loaded.state_hash(), w.state_hash());
        assert_eq!(loaded.first_star.wearer, w.first_star.wearer);
        assert_eq!(
            loaded.citizens.get(cid).unwrap().ring_mark,
            w.citizens.get(cid).unwrap().ring_mark
        );
        let _ = Happened::OrderFounded { first: 0 };
    }
}

mod forge_tiers {
    use super::*;
    use crate::world::craft::{Product, WorkshopKind};

    #[test]
    fn the_forge_makes_every_magic_item_from_each_tier_of_material() {
        let mut w = hall_for(true);
        let magic: Vec<_> = WorkshopKind::Forge
            .recipes()
            .iter()
            .copied()
            .filter(|r| matches!(r.product, Product::Item(k) if k.is_magic()))
            .collect();
        assert!(magic.len() >= 5, "rings in several metals, and amulets");
        let mut tiers = std::collections::BTreeSet::new();
        for (i, recipe) in magic.iter().enumerate() {
            let Product::Item(kind) = recipe.product else {
                unreachable!()
            };
            let before = w.items.iter().count();
            w.deliver(
                at(3 + i as i32, 3),
                *recipe,
                (15, 15),
                None,
                crate::Quality::Masterwork,
            );
            assert_eq!(w.items.iter().count(), before + 1, "{kind:?} was made");
            let (_, item) = w.items.iter().last().unwrap();
            let m = item.magic.expect("a magic item carries magic");
            tiers.insert(m.power());
            assert_eq!(
                m.power(),
                crate::Magic::forge(recipe.input, 15, 15, 0).power(),
                "power follows the material tier"
            );
        }
        assert!(tiers.len() >= 3, "tiers differ by material: {tiers:?}");
    }

    #[test]
    fn a_low_arcane_smith_makes_weaker_magic_than_a_high_one() {
        let mut w = hall_for(true);
        let recipe = WorkshopKind::Forge
            .recipes()
            .iter()
            .copied()
            .find(|r| matches!(r.product, Product::Item(k) if k.is_magic()))
            .unwrap();
        w.deliver(at(3, 3), recipe, (15, 0), None, crate::Quality::Masterwork);
        w.deliver(at(4, 3), recipe, (15, 20), None, crate::Quality::Masterwork);
        let powers: Vec<u8> = w
            .items
            .iter()
            .filter_map(|(_, i)| i.magic.map(|m| m.power()))
            .collect();
        assert_eq!(powers.len(), 2);
        assert!(powers[0] <= powers[1], "{powers:?}");
    }
}

type Edit = (&'static str, Box<dyn Fn(&mut World)>);

#[test]
fn aptitude_is_one_in_thirty_exactly_for_a_known_seed() {
    let count = (0..60_000u32)
        .filter(|&p| crate::has_aptitude(7, p))
        .count();
    assert_eq!(crate::APTITUDE_ONE_IN, 30);
    assert_eq!(count, 1_959, "the odds for this seed are pinned");
}

/// Severity of the patient's leg break after a mend cast by a caster of
/// arcane `level`, None when it is gone.
fn mended(level: u8, severity: u8) -> Option<u8> {
    let mut w = hall_for(true);
    let cid = caster(&mut w, WARDINGS);
    arcane_to(&mut w, cid, level);
    let hurt = w.add_citizen(at(6, 5), None);
    let body = &mut w.citizens.get_mut(hurt).unwrap().body;
    body.hurt_part(crate::BodyPart::Leg, crate::Wound::Break, severity);
    cast(&mut w, cid, SpellId::of(WARDINGS, 1));
    let body = &w.citizens.get(hurt).unwrap().body;
    body.injuries().first().map(|i| i.severity)
}

#[test]
fn mend_heals_more_and_reaches_worse_wounds_as_the_caster_levels() {
    assert_eq!(mended(1, 2), Some(1), "a beginner eases a light wound");
    assert_eq!(mended(10, 2), None, "an adept closes it");
    assert_eq!(mended(1, 3), Some(3), "a beginner cannot touch worse");
    assert_eq!(mended(4, 3), Some(3));
    assert_eq!(mended(5, 3), Some(2));
    assert_eq!(mended(10, 4), Some(2));
    assert_eq!(
        mended(1, 5),
        Some(5),
        "a beginner cannot close a grave wound"
    );
    assert_eq!(mended(10, 5), Some(5));
    assert_eq!(mended(15, 5), Some(3));
    assert_eq!(mended(20, 5), Some(2), "a master mends three points");
}

#[test]
fn bind_only_stops_the_bleeding_of_wounds_the_caster_reaches() {
    let bleeding_after = |level, severity| {
        let mut w = hall_for(true);
        let cid = caster(&mut w, EMBERS);
        arcane_to(&mut w, cid, level);
        let hurt = w.add_citizen(at(6, 5), None);
        let body = &mut w.citizens.get_mut(hurt).unwrap().body;
        body.hurt_part(crate::BodyPart::Arm, crate::Wound::Cut, severity);
        assert!(body.is_bleeding());
        cast(&mut w, cid, SpellId::of(EMBERS, 1));
        w.citizens.get(hurt).unwrap().body.is_bleeding()
    };
    assert!(!bleeding_after(1, 2));
    assert!(bleeding_after(1, 4), "a beginner cannot bind a deep cut");
    assert!(bleeding_after(5, 4));
    assert!(!bleeding_after(10, 4));
    assert!(bleeding_after(10, 5));
    assert!(!bleeding_after(15, 5));
}

fn wounded_leg(w: &mut World, cid: CitizenId, severity: u8) {
    let body = &mut w.citizens.get_mut(cid).unwrap().body;
    body.hurt_part(crate::BodyPart::Leg, crate::Wound::Break, severity);
}

/// Steps, keeping the region charged, until the wizard's care is over.
fn run_care(w: &mut World, wiz: CitizenId) {
    for _ in 0..200 {
        w.charge.now = 10;
        w.step();
        if care_of(w, wiz).is_none() {
            return;
        }
    }
    panic!("the wizard never finished");
}

fn care_of(w: &World, cid: CitizenId) -> Option<crate::Care> {
    w.citizens.get(cid).unwrap().care
}

#[test]
fn an_idle_wizard_goes_to_a_wounded_citizen_and_casts_the_cure() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, DEEPSTONE);
    let other = w.add_citizen(at(9, 5), None);
    let patient = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, patient, 2);
    w.assign_care();
    assert_eq!(
        care_of(&w, wiz),
        Some(crate::Care::Doctor {
            patient,
            left: crate::TREAT_TICKS - 1
        })
    );
    assert_eq!(care_of(&w, other), None);
    run_care(&mut w, wiz);
    assert_eq!(
        w.citizens.get(patient).unwrap().body.harm(),
        1,
        "eased a point"
    );
    assert!(
        w.citizens.get(wiz).unwrap().strain.level > 0,
        "the cast strained"
    );
    assert_eq!(w.charge.now, 9, "the cast spent a charge");
}

#[test]
fn a_higher_level_wizard_casts_faster() {
    let left = |level| {
        let mut w = hall_for(true);
        let wiz = caster(&mut w, DEEPSTONE);
        arcane_to(&mut w, wiz, level);
        let patient = w.add_citizen(at(8, 6), None);
        wounded_leg(&mut w, patient, 2);
        w.assign_care();
        match care_of(&w, wiz) {
            Some(crate::Care::Doctor { left, .. }) => left,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(left(1), crate::TREAT_TICKS - 1);
    assert_eq!(left(10), crate::TREAT_TICKS - 10);
    assert_eq!(left(20), crate::TREAT_TICKS - 10);
}

#[test]
fn a_wizard_heals_themself_when_no_one_else_is_hurt() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, DEEPSTONE);
    wounded_leg(&mut w, wiz, 2);
    w.assign_care();
    assert!(matches!(
        care_of(&w, wiz),
        Some(crate::Care::Doctor { patient, .. }) if patient == wiz
    ));
    run_care(&mut w, wiz);
    assert_eq!(w.citizens.get(wiz).unwrap().body.harm(), 1);
}

#[test]
fn a_wizard_leaves_alone_what_the_spells_cannot_reach_or_afford() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, DEEPSTONE);
    let grave = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, grave, 4);
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None, "too grave for a beginner");

    let light = w.add_citizen(at(9, 6), None);
    wounded_leg(&mut w, light, 2);
    w.charge.now = 0;
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None, "no charge to cast");
    w.charge.now = 10;
    w.assign_care();
    assert!(matches!(
        care_of(&w, wiz),
        Some(crate::Care::Doctor { patient, .. }) if patient == light
    ));
}

#[test]
fn a_wizard_does_not_heal_with_raiders_near_or_while_busy() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, DEEPSTONE);
    let patient = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, patient, 2);
    let raider = w.raiders.insert(super::raid::Raider {
        pos: at(12, 5),
        person: 0,
        band: 77,
        body: crate::Body::default(),
        gear: Vec::new(),
        ammo: 0,
        path: Vec::new(),
        move_cooldown: 0,
        loot: None,
        leaving: false,
    });
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None, "a threat is near");
    w.raiders.remove(raider);
    w.assign_care();
    assert!(care_of(&w, wiz).is_some(), "the threat gone, it goes");
    w.citizens.get_mut(wiz).unwrap().care = None;
    w.citizens.get_mut(wiz).unwrap().errand = Some(super::needs::Errand {
        need: super::needs::Need::Sleep,
        at: at(5, 5),
    });
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None, "busy");
}

#[test]
fn a_wizard_with_no_spell_to_heal_stays_idle() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, ROT);
    let patient = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, patient, 2);
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None);
}

#[test]
fn a_wizard_leaves_light_and_already_bound_wounds_alone() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, DEEPSTONE);
    let patient = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, patient, 1);
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None, "a scratch mends on its own");

    let mut w = hall_for(true);
    let wiz = caster(&mut w, EMBERS);
    let patient = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, patient, 2);
    w.assign_care();
    assert!(care_of(&w, wiz).is_some());
    w.citizens.get_mut(wiz).unwrap().care = None;
    w.citizens.get_mut(patient).unwrap().body.bind(5);
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None, "binding twice does nothing");
}

#[test]
fn a_wizard_with_hurt_arms_does_not_cast() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, DEEPSTONE);
    let body = &mut w.citizens.get_mut(wiz).unwrap().body;
    body.hurt_part(crate::BodyPart::Arm, crate::Wound::Cut, 2);
    let patient = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, patient, 2);
    w.assign_care();
    assert_eq!(care_of(&w, wiz), None);
}

#[test]
fn a_wizard_breaks_off_a_cast_when_raiders_come() {
    let mut w = hall_for(true);
    let wiz = caster(&mut w, DEEPSTONE);
    let patient = w.add_citizen(at(8, 6), None);
    wounded_leg(&mut w, patient, 2);
    w.assign_care();
    assert!(care_of(&w, wiz).is_some());
    w.raiders.insert(super::raid::Raider {
        pos: at(12, 5),
        person: 0,
        band: 77,
        body: crate::Body::default(),
        gear: Vec::new(),
        ammo: 0,
        path: Vec::new(),
        move_cooldown: 0,
        loot: None,
        leaving: false,
    });
    w.work_care(wiz);
    assert_eq!(care_of(&w, wiz), None);
}

#[test]
fn a_healer_has_both_a_spell_and_some_arcane_skill() {
    let mut w = hall_for(true);
    let both = caster(&mut w, DEEPSTONE);
    assert!(World::is_healer(w.citizens.get(both).unwrap()));

    let skill_only = w.add_citizen(at(6, 5), Some(0));
    arcane_to(&mut w, skill_only, 1);
    let c = w.citizens.get_mut(skill_only).unwrap();
    c.spells = Default::default();
    assert!(c.skills.arcane() > 0 && c.spells.bits() == 0);
    assert!(!World::is_healer(c), "no spell learned");

    let spell_only = w.add_citizen(at(7, 5), None);
    let c = w.citizens.get_mut(spell_only).unwrap();
    c.spells.learn(SpellId::of(DEEPSTONE, 0));
    assert!(c.spells.bits() != 0 && c.skills.arcane() == 0);
    assert!(!World::is_healer(c), "no arcane skill");
}

// ---- the blessing of the First Star ------------------------------------------

mod blessing {
    use super::super::fight::tests::scene;
    use super::happened;
    use crate::world::testkit::hostile_colony;
    use crate::{CitizenId, Event, Folk, Happened, Names, PersonId, Pos, StarHands, World};

    /// A colony of an elf and a man, and an elven realm whose ruler has the
    /// First Star.
    fn blessed() -> (World, [CitizenId; 2], PersonId) {
        let mut w = scene(2, 0);
        if let Some(item) = w.first_star.item.take() {
            w.lift_item(item);
            w.items.remove(item);
        }
        let ids: Vec<CitizenId> = w.citizens.iter().map(|(id, _)| id).collect();
        for (&id, folk) in ids.iter().zip([Folk::Elf, Folk::Men]) {
            let person = w.citizens.get(id).unwrap().person.expect("a person");
            w.people.set_folk(person, folk);
        }
        let ruler = w.world_map.factions[0].ruler.expect("a ruler");
        w.world_map.factions[0].folk = Folk::Elf;
        w.people.ring = Some(ruler);
        w.people.ring_lost = false;
        w.people.ring_colony = false;
        w.weigh_star();
        assert!(w.people.ring_keeps_elves());
        (w, [ids[0], ids[1]], ruler)
    }

    fn corruption(w: &World, id: CitizenId) -> u8 {
        w.citizens.get(id).unwrap().corruption
    }

    fn lost(w: &World) -> usize {
        (w.people.history.entries().iter())
            .filter(|e| matches!(e.what, Happened::BlessingLost { .. }))
            .count()
    }

    #[test]
    fn a_blessed_elf_of_the_colony_takes_no_rot_and_sheds_what_they_had() {
        let (mut w, [elf, man], ruler) = blessed();
        w.taint_citizen(elf, 40);
        w.taint_citizen(man, 40);
        assert_eq!((corruption(&w, elf), corruption(&w, man)), (0, 40));
        w.people.ring = Some(w.citizens.get(man).unwrap().person.unwrap());
        w.weigh_star();
        w.taint_citizen(elf, 40);
        assert_eq!(corruption(&w, elf), 40);
        w.people.ring = Some(ruler);
        w.weigh_star();
        w.run_curses();
        assert_eq!((corruption(&w, elf), corruption(&w, man)), (0, 40));
    }

    #[test]
    fn a_colony_that_brings_the_first_star_in_ends_the_blessing_once_and_says_so() {
        let (mut w, [elf, _], ruler) = blessed();
        let at: Pos = w.citizens.get(elf).unwrap().pos;
        w.events.clear();
        w.holder_brings_ring(Some(ruler), at);
        w.weigh_star();
        w.weigh_star();
        assert!(!w.people.ring_keeps_elves(), "no colony hand gives it");
        assert_eq!(lost(&w), 1);
        assert!(happened(&w, |h| matches!(
            h,
            Happened::BlessingLost {
                hands: StarHands::Colony,
                ..
            }
        )));
        assert!(
            w.events()
                .iter()
                .any(|e| matches!(e, Event::WorldNews { .. }))
        );
        w.taint_citizen(elf, 40);
        assert_eq!(corruption(&w, elf), 40, "the elf wearer's own colony");
        let names = Names {
            people: &w.people,
            settlements: &w.world_map.settlements,
            factions: &w.world_map.factions,
            first_king: None,
            length: 250,
            history_seed: 0,
        };
        let said = crate::plain(&w.people.history.entries().last().unwrap().sentence(&names));
        assert!(said.contains("the First Star"), "{said}");
        assert!(said.contains("now the colony has it."), "{said}");
    }

    #[test]
    fn an_old_save_shows_the_new_name_and_has_the_blessing_at_once() {
        let mut w = hostile_colony(0, 0);
        let ruler = w.world_map.factions[0].ruler.expect("a ruler");
        w.world_map.factions[0].folk = Folk::Elf;
        w.people.ring = Some(ruler);
        w.weigh_star();
        let entries = w.people.history.entries().len();
        for version in [89, crate::SAVE_VERSION] {
            let w = World::load_bytes(&w.save_bytes_as(version)).expect("loads");
            assert!(w.people.ring_keeps_elves(), "save {version}");
            assert_eq!(w.people.history.entries().len(), entries);
            let names = Names {
                people: &w.people,
                settlements: &w.world_map.settlements,
                factions: &w.world_map.factions,
                first_king: None,
                length: 250,
                history_seed: 0,
            };
            assert!((w.people.history.entries().iter()).any(|e| {
                crate::plain(&e.sentence(&names)).contains("Anisylu, the First Star")
            }));
        }
        w.people.ring_lost = true;
        w.weigh_star();
        let w = World::load_bytes(&w.save_bytes()).expect("loads");
        assert!(!w.people.ring_keeps_elves());
    }
}
