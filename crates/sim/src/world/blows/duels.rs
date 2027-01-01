//! Fights on paper, blow by blow with the real numbers, to
//! see what a change of weapon does to raids and to demons. The tables
//! are printed by
//! `cargo test -p sim --lib duels -- --ignored --nocapture`.

use super::super::squads::SQUAD_FLEE_AT;
use super::super::{BLEED_PERIOD, Body, MonsterAttack, STRIKE_TICKS, Stuff};
use super::*;
use crate::material::{IRON_BAR, LEATHER, STEEL_BAR};

const FIVE: usize = 5;
const SEEDS: u64 = 200;
/// Rounds a fight is given before it counts as one without an end.
const ROUNDS: u64 = 3000;
const SALT: u64 = 0x6d1f_92c3_7ab4_e805;
const WEAPONS: [ItemKind; 3] = [ItemKind::Sword, ItemKind::Spear, ItemKind::Hammer];
const DEMONS: [Stuff; 10] = [
    Stuff::Iron,
    Stuff::Gold,
    Stuff::Obsidian,
    Stuff::Ice,
    Stuff::Salt,
    Stuff::Mist,
    Stuff::Smoke,
    Stuff::Fire,
    Stuff::Shadow,
    Stuff::Blood,
];

fn kit(weapon: ItemKind, metal: MaterialId, armour: Option<MaterialId>) -> Kit {
    let worn = [
        ItemKind::Shield,
        ItemKind::Helm,
        ItemKind::Mail,
        ItemKind::Greaves,
    ];
    let pieces = armour
        .into_iter()
        .flat_map(|m| worn.map(|k| (k, m, Quality::Plain)));
    Kit::new(
        std::iter::once((weapon, metal, Quality::Plain)).chain(pieces),
        0,
    )
}

/// Bleeds the living until no one bleeds, with no doctor about.
fn bleed_out(side: &mut [Body], rng: &mut Rng) {
    while side.iter().any(|b| b.is_bleeding() && !b.lethal()) {
        for b in side.iter_mut().filter(|b| b.is_bleeding() && !b.lethal()) {
            b.bleed_step(rng);
        }
    }
}

fn up(b: &Body) -> bool {
    !b.lethal() && b.hands_free() && b.harm() < DOWN_AT
}

fn fit(b: &Body) -> bool {
    !b.lethal() && b.hands_free() && b.harm() < SQUAD_FLEE_AT
}

/// What came of many fights, in hundredths.
#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    won: u64,
    lost: u64,
    rounds: u64,
    dead: u64,
    foes_dead: u64,
}

impl Tally {
    fn row(&self) -> String {
        let n = SEEDS as f32;
        let per = |x: u64| x as f32 / n;
        format!(
            "{:5.1}% {:5.1}% {:7.1} {:5.2} {:5.2}",
            100.0 * per(self.won),
            100.0 * per(self.lost),
            per(self.rounds),
            per(self.dead),
            per(self.foes_dead)
        )
    }
}

/// Five against five, both sides with a raider's build.
fn skirmish(ours: &Kit, theirs: &Kit) -> Tally {
    let mut t = Tally::default();
    for seed in 0..SEEDS {
        let mut rng = Rng::mixed(seed ^ SALT);
        let mut sides = [vec![Body::default(); FIVE], vec![Body::default(); FIVE]];
        let mut round = 0;
        while round < ROUNDS && sides.iter().all(|s| s.iter().any(up)) {
            round += 1;
            let mut blows = Vec::new();
            for by in 0..2 {
                let (kit, against) = if by == 0 {
                    (ours, theirs)
                } else {
                    (theirs, ours)
                };
                for i in (0..FIVE).filter(|&i| up(&sides[by][i])) {
                    let foes = &sides[1 - by];
                    let at = (0..FIVE).map(|n| (i + n) % FIVE).find(|&n| up(&foes[n]));
                    if let Some(at) = at
                        && let Outcome::Hurt(part, wound, points) =
                            resolve(&mut rng, Stats::RAIDER, kit, against)
                    {
                        blows.push((1 - by, at, part, wound, points));
                    }
                }
            }
            for (side, at, part, wound, points) in blows {
                sides[side][at].hurt_part(part, wound, points);
            }
            if (round * STRIKE_TICKS) % BLEED_PERIOD < STRIKE_TICKS {
                for b in sides.iter_mut().flatten().filter(|b| b.is_bleeding()) {
                    b.bleed_step(&mut rng);
                }
            }
        }
        let standing = sides.each_ref().map(|s| s.iter().any(up));
        t.won += u64::from(standing == [true, false]);
        t.lost += u64::from(standing == [false, true]);
        t.rounds += round;
        for s in &mut sides {
            bleed_out(s, &mut rng);
        }
        let dead = sides
            .each_ref()
            .map(|s| s.iter().filter(|b| b.lethal()).count() as u64);
        t.dead += dead[0];
        t.foes_dead += dead[1];
    }
    t
}

/// A trained squad of five against one demon made of `stuff`, until it is
/// dead or none of them can fight.
fn demon_fight(ours: &Kit, stuff: Stuff) -> Tally {
    let d = stuff.def();
    let hide = Kit::stuff(d.cover, d.edge, d.blunt);
    let size = (36 * d.hp / 100).clamp(3, 40) as u8;
    let mut attacks = vec![MonsterAttack::Bite];
    attacks.extend(d.attack);
    let trained = Stats {
        level: 3,
        ..Stats::RAIDER
    };
    let mut t = Tally::default();
    for seed in 0..SEEDS {
        let mut rng = Rng::mixed(seed ^ SALT);
        let mut squad = vec![Body::default(); FIVE];
        let mut demon = Body::default();
        let mut round = 0;
        while round < ROUNDS && demon.harm() < size && squad.iter().any(fit) {
            round += 1;
            let attack = attacks[round as usize % attacks.len()];
            let mut power = 600 * d.power / 100;
            if attack == MonsterAttack::Fire {
                power = power * d.fire / 100;
            }
            let by = Stats {
                power,
                ..Stats::RAIDER
            };
            let strikers = squad.iter().filter(|b| fit(b)).count();
            for b in squad.iter_mut().filter(|b| fit(b)).take(4) {
                if let Outcome::Hurt(part, _, points) = resolve(&mut rng, by, &Kit::default(), ours)
                {
                    let (wound, points) = match attack {
                        MonsterAttack::Bite => (Wound::Cut, points),
                        MonsterAttack::Fire => (Wound::Burn, points),
                        MonsterAttack::Poison => (Wound::Cut, points.max(2)),
                    };
                    b.hurt_part(part, wound, points);
                }
            }
            for _ in 0..strikers {
                if let Outcome::Hurt(part, wound, points) = resolve(&mut rng, trained, ours, &hide)
                {
                    demon.hurt_beast(part, wound, points);
                }
            }
            if (round * STRIKE_TICKS) % BLEED_PERIOD < STRIKE_TICKS {
                for b in squad.iter_mut().filter(|b| b.is_bleeding()) {
                    b.bleed_step(&mut rng);
                }
            }
        }
        t.won += u64::from(demon.harm() >= size);
        t.lost += u64::from(demon.harm() < size && !squad.iter().any(fit));
        t.rounds += round;
        bleed_out(&mut squad, &mut rng);
        t.dead += squad.iter().filter(|b| b.lethal()).count() as u64;
    }
    t
}

#[test]
#[ignore = "prints the tables"]
fn tables() {
    println!("ours v theirs, armour            won   lost  rounds  dead  foes dead");
    for armour in [None, Some(LEATHER), Some(IRON_BAR)] {
        for a in WEAPONS {
            for b in WEAPONS {
                let t = skirmish(&kit(a, IRON_BAR, armour), &kit(b, IRON_BAR, armour));
                let worn = armour.map_or("none", gear_word);
                println!("{:10} v {:10} {worn:8} {}", a.name(), b.name(), t.row());
            }
        }
    }
    println!("five v demon                     won   lost  rounds  dead");
    for metal in [IRON_BAR, STEEL_BAR] {
        for stuff in DEMONS {
            for a in WEAPONS {
                let t = demon_fight(&kit(a, metal, Some(metal)), stuff);
                let word = gear_word(metal);
                println!(
                    "{word:5} {:10} v {:9} {}",
                    a.name(),
                    stuff.def().name,
                    t.row()
                );
            }
        }
    }
}
