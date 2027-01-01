//! Fight tables. Raids are run on paper, blow by blow with the real
//! numbers; demons and great beasts are fought in a real world. The
//! tables are printed by
//! `cargo test -p sim --lib duels -- --ignored --nocapture`.

use super::super::squads::Worn;
use super::super::{BLEED_PERIOD, Body, STRIKE_TICKS, Stuff, testkit};
use super::*;
use crate::BeastKind;
use crate::material::{IRON_BAR, LEATHER, STEEL_BAR, WOOD};
use crate::world::fire::FIRE_PERIOD;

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

/// Who a squad of the fight tables meets: the demon of the deep, or a
/// great beast from its lair.
#[derive(Clone, Copy)]
enum Foe {
    Demon(Stuff),
    Beast(BeastKind),
}

const BEASTS: [BeastKind; 4] = [
    BeastKind::Roc,
    BeastKind::Hydra,
    BeastKind::Titan,
    BeastKind::Demon,
];
/// Squad sizes and the metals and weapons each is armed with.
const SQUADS: [usize; 4] = [1, 3, 5, 10];
const METALS: [MaterialId; 2] = [IRON_BAR, STEEL_BAR];
const ARMS: [ItemKind; 2] = [ItemKind::Sword, ItemKind::Hammer];
/// Fighting skill of a trained soldier.
const TRAINED: u8 = 3;
/// Ticks a fight is given before it counts as one without an end.
const LIMIT: u64 = 24_000;

impl Foe {
    fn name(self) -> &'static str {
        match self {
            Foe::Demon(stuff) => stuff.def().name,
            Foe::Beast(kind) => kind.def().name,
        }
    }

    fn all() -> impl Iterator<Item = Foe> {
        let demons = DEMONS.into_iter().map(Foe::Demon);
        demons.chain(BEASTS.into_iter().map(Foe::Beast))
    }
}

/// What came of one fight in the world.
struct Fight {
    won: bool,
    dead: u64,
    ticks: u64,
}

/// `n` trained soldiers in one squad, each armed and armoured in `metal`,
/// against `foe` on open floor, run by the game's own fighting, walking,
/// bleeding and fire until the foe is dead or no soldier can fight.
fn arena(foe: Foe, n: usize, weapon: ItemKind, metal: MaterialId, seed: u64) -> Fight {
    let mut w = testkit::hall();
    let start = seed * 100_000 + seed % STRIKE_TICKS;
    w.tick = start;
    let worn: Vec<Worn> = [
        weapon,
        ItemKind::Shield,
        ItemKind::Helm,
        ItemKind::Mail,
        ItemKind::Greaves,
    ]
    .into_iter()
    .map(|kind| Worn {
        kind,
        material: metal,
        quality: Quality::Plain,
    })
    .collect();
    let squad: Vec<CitizenId> = (0..n as i32)
        .map(|i| {
            let id = testkit::citizen(&mut w, 16 - i / 5, 6 + i % 5);
            let c = w.citizens.get_mut(id).expect("live");
            c.arms.worn.clone_from(&worn);
            while c.skills.fighting() < TRAINED {
                c.skills.practice_fighting();
            }
            id
        })
        .collect();
    w.add_squad();
    w.squads[0].members.clone_from(&squad);
    let at = Pos::new(20, 8, testkit::Z);
    match foe {
        Foe::Demon(stuff) => w.place_true_demon(stuff, at),
        Foe::Beast(kind) => w.place_megabeast(kind, at),
    }
    while w.tick - start < LIMIT
        && !w.monsters.list.is_empty()
        && squad.iter().any(|&c| w.squad_can_fight(c))
    {
        if w.tick.is_multiple_of(BLEED_PERIOD) {
            w.bleed();
        }
        if w.tick % FIRE_PERIOD == 5 {
            w.burn();
        }
        w.monsters_tick();
        w.move_citizens();
        w.tick += 1;
    }
    let ticks = w.tick - start;
    let won = w.monsters.list.is_empty();
    while squad
        .iter()
        .any(|&c| w.citizens.get(c).is_some_and(|c| c.body.is_bleeding()))
    {
        w.bleed();
        w.tick += BLEED_PERIOD;
    }
    let dead = squad
        .iter()
        .filter(|&&c| w.citizens.get(c).is_none())
        .count() as u64;
    Fight { won, dead, ticks }
}

/// Many fights of one cell of the tables.
#[derive(Debug, Default, Clone, Copy)]
struct Cell {
    /// Share of fights won, in percent.
    won: f32,
    /// Mean of the squad's dead.
    dead: f32,
    /// Mean length in blows of one fighter.
    rounds: f32,
}

fn cell(foe: Foe, n: usize, weapon: ItemKind, metal: MaterialId, seeds: u64) -> Cell {
    let (mut won, mut dead, mut ticks) = (0, 0, 0);
    for seed in 0..seeds {
        let f = arena(foe, n, weapon, metal, seed);
        won += u64::from(f.won);
        dead += f.dead;
        ticks += f.ticks;
    }
    let per = |x: u64| x as f32 / seeds as f32;
    Cell {
        won: 100.0 * per(won),
        dead: per(dead),
        rounds: per(ticks) / STRIKE_TICKS as f32,
    }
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
}

#[test]
#[ignore = "prints the tables"]
fn foes() {
    println!("squad, metal, weapon v foe: won, own dead, rounds");
    let mut rows = Vec::new();
    for n in SQUADS {
        let wood = (n == 5).then_some(WOOD);
        for metal in wood.into_iter().chain(METALS) {
            for weapon in ARMS {
                rows.push((n, metal, weapon));
            }
        }
    }
    let tables: Vec<Vec<Cell>> = std::thread::scope(|scope| {
        let running: Vec<_> = Foe::all()
            .map(|foe| {
                let rows = &rows;
                scope.spawn(move || {
                    let one = |&(n, metal, weapon)| cell(foe, n, weapon, metal, SEEDS);
                    rows.iter().map(one).collect::<Vec<Cell>>()
                })
            })
            .collect();
        running
            .into_iter()
            .map(|t| t.join().expect("ran"))
            .collect()
    });
    for (foe, table) in Foe::all().zip(tables) {
        for (&(n, metal, weapon), c) in rows.iter().zip(table) {
            println!(
                "{n:2} {:6} {:10} v {:9} {:5.1}% {:5.2} {:7.1}",
                gear_word(metal),
                weapon.name(),
                foe.name(),
                c.won,
                c.dead,
                c.rounds
            );
        }
    }
}

/// The strength Ryan asked for (#216), on fixed seeds with wide margins.
#[test]
fn a_demon_costs_five_in_steel_and_beats_five_in_iron() {
    const RUNS: u64 = 40;
    std::thread::scope(|scope| {
        for stuff in DEMONS {
            scope.spawn(move || {
                let right = match stuff {
                    Stuff::Gold => ItemKind::Sword,
                    _ => ItemKind::Hammer,
                };
                let wrong = match right {
                    ItemKind::Sword => ItemKind::Hammer,
                    _ => ItemKind::Sword,
                };
                let run = |weapon, metal| cell(Foe::Demon(stuff), FIVE, weapon, metal, RUNS);
                let c = run(right, STEEL_BAR);
                assert!(c.won >= 50.0, "{stuff:?} steel won {}", c.won);
                assert!(
                    (0.4..=2.4).contains(&c.dead),
                    "{stuff:?} steel dead {}",
                    c.dead
                );
                let c = run(right, IRON_BAR);
                assert!(c.won <= 45.0, "{stuff:?} iron won {}", c.won);
                // Fire takes every weapon alike, so it has no wrong one.
                if stuff != Stuff::Fire {
                    let c = run(wrong, STEEL_BAR);
                    assert!(c.won <= 60.0, "{stuff:?} wrong weapon won {}", c.won);
                }
            });
        }
    });
}

#[test]
fn three_good_soldiers_can_still_take_a_small_great_beast() {
    let roc = Foe::Beast(BeastKind::Roc);
    let c = cell(roc, 3, ItemKind::Sword, STEEL_BAR, 40);
    assert!(c.won >= 90.0, "won {}", c.won);
}
