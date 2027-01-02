//! Review sheets and animations of the creature art, written by an ignored
//! test from the real `Art` (`I135_OUT=dir cargo test ... dump_creatures
//! -- --include-ignored`).

use super::preview::Canvas;
use super::shapes::{Part, from_above};
use super::{
    Art, Baked, CitizenLook, CreaturePose, Facing, Folk, LifeStage, MonsterLook, Outfit, Pose, Sex,
    animal_strip, monster_strip, raider_start, raider_strip,
};
use sim::{Pos, Species};
use std::path::Path;

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(std::env::var("I135_OUT").expect("set I135_OUT"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cut(strip: &[u8], side: usize, i: usize, n: usize) -> Vec<u8> {
    let mut f = vec![0u8; side * side * 4];
    for y in 0..side {
        let from = (y * n + i) * side * 4;
        f[y * side * 4..(y + 1) * side * 4].copy_from_slice(&strip[from..from + side * 4]);
    }
    f
}

fn frames_of(strip: &[u8], side: usize, n: usize) -> Vec<Vec<u8>> {
    (0..n).map(|i| cut(strip, side, i, n)).collect()
}

/// Each row is a look: its frames across, then a gap.
fn sheet(rows: &[Vec<Vec<u8>>], side: usize, zoom: usize) -> Canvas {
    let cell = (side + 2) * zoom;
    let wide = rows.iter().map(Vec::len).max().unwrap_or(1);
    let mut c = Canvas::new(wide * cell, rows.len() * cell);
    for (r, row) in rows.iter().enumerate() {
        for (i, f) in row.iter().enumerate() {
            c.blit((i * cell, r * cell), f, side, zoom, false);
        }
    }
    c
}

fn cycle_gif(out: &Path, name: &str, frames: &[Vec<u8>], side: usize, order: &[usize]) {
    let cell = (side + 4) * 2;
    let shots: Vec<Canvas> = order
        .iter()
        .cycle()
        .take(order.len() * 3)
        .map(|&i| {
            let mut c = Canvas::new(cell, cell);
            c.blit((4, 4), &frames[i], side, 2, false);
            c
        })
        .collect();
    super::preview::gif(&out.join(name), &shots, 14);
}

fn animal_name(s: Species) -> String {
    format!("{s:?}").to_lowercase()
}

fn monster_name(l: MonsterLook) -> String {
    format!(
        "{:?}{}",
        l.shape,
        if l.forgotten { "_forgotten" } else { "" }
    )
    .replace(['(', ')'], "_")
    .to_lowercase()
}

#[test]
#[ignore]
fn dump_creatures() {
    let out = out_dir();
    let art = Baked::new();
    let mut walk = Vec::new();
    let mut idle = Vec::new();
    for s in Species::EVERY {
        let mut w = Vec::new();
        let mut i = Vec::new();
        for tame in [false, true] {
            let f = frames_of(&animal_strip(&art, s, tame), 32, 7);
            w.extend(f[..4].iter().cloned());
            i.extend(f[4..].iter().cloned());
            if !tame {
                cycle_gif(
                    &out,
                    &format!("walk_{}.gif", animal_name(s)),
                    &f,
                    32,
                    &[0, 1, 2, 3],
                );
                cycle_gif(
                    &out,
                    &format!("idle_{}.gif", animal_name(s)),
                    &f,
                    32,
                    &[4, 4, 5, 5, 4, 4, 6, 6, 4],
                );
            }
        }
        walk.push(w);
        idle.push(i);
    }
    for z in [1, 4] {
        sheet(&walk, 32, z).save(&out.join(format!("animals_walk_{z}x.png")));
        sheet(&idle, 32, z).save(&out.join(format!("animals_idle_{z}x.png")));
    }
    let looks = MonsterLook::every();
    let mut small = Vec::new();
    let mut big = Vec::new();
    for l in &looks {
        let side = l.side();
        let f = frames_of(&monster_strip(&art, *l), side, 10);
        let name = monster_name(*l);
        cycle_gif(&out, &format!("walk_{name}.gif"), &f, side, &[0, 1, 2, 3]);
        cycle_gif(
            &out,
            &format!("idle_{name}.gif"),
            &f,
            side,
            &[4, 4, 5, 5, 4, 4, 6, 6, 4],
        );
        cycle_gif(
            &out,
            &format!("attack_{name}.gif"),
            &f,
            side,
            &[7, 8, 9, 4, 4],
        );
        if side == 64 {
            for (part, range) in [("walk", 0..4), ("idle", 4..7), ("attack", 7..10)] {
                sheet(&[f[range].to_vec()], 64, 8)
                    .save(&out.join(format!("monster_{name}_{part}_8x.png")));
            }
            big.push(f);
        } else {
            small.push(f);
        }
    }
    sheet(&big, 64, 2).save(&out.join("monsters_beasts_2x.png"));
    for z in [1, 4] {
        sheet(&small, 32, z * 2).save(&out.join(format!("monsters_cave_{z}x.png")));
        sheet(&big, 64, z).save(&out.join(format!("monsters_beasts_{z}x.png")));
    }
}

#[test]
#[ignore]
fn dump_masks() {
    let out = out_dir();
    let art = Baked::new();
    let mut text = String::new();
    for l in MonsterLook::every().iter().filter(|l| !l.forgotten) {
        let side = l.side();
        let rgba = art.monster(*l);
        text += &format!("== {:?}\n   ", l.shape);
        for x in 0..side {
            text.push(char::from(b'0' + (x % 10) as u8));
        }
        text.push('\n');
        for y in 0..side {
            text += &format!("{y:2} ");
            for x in 0..side {
                text.push(if rgba[(y * side + x) * 4 + 3] > 0 {
                    '#'
                } else {
                    '.'
                });
            }
            text.push('\n');
        }
    }
    std::fs::write(out.join("masks.txt"), text).unwrap();
}

/// Before and after, side by side: the base drawing, then a walk step, an
/// idle breath and a blow.
#[test]
#[ignore]
fn dump_compare() {
    let out = out_dir();
    let art = Baked::new();
    let mut rows = Vec::new();
    for s in Species::EVERY {
        let f = frames_of(&animal_strip(&art, s, true), 32, 7);
        rows.push(vec![f[0].clone(), f[1].clone(), f[3].clone(), f[5].clone()]);
    }
    sheet(&rows, 32, 4).save(&out.join("compare_animals_4x.png"));
    let (mut small, mut big) = (Vec::new(), Vec::new());
    for l in MonsterLook::every().iter().filter(|l| !l.forgotten) {
        let f = frames_of(&monster_strip(&art, *l), l.side(), 10);
        let row = vec![
            f[0].clone(),
            f[1].clone(),
            f[3].clone(),
            f[5].clone(),
            f[7].clone(),
            f[8].clone(),
            f[9].clone(),
        ];
        if l.side() == 64 {
            big.push(row);
        } else {
            small.push(row);
        }
    }
    sheet(&small, 32, 4).save(&out.join("compare_cave_4x.png"));
    sheet(&big, 64, 3).save(&out.join("compare_beasts_3x.png"));
}

/// A citizen, a raider, animals and a great beast on one lawn.
#[test]
#[ignore]
fn dump_everyone() {
    let out = out_dir();
    let art = Baked::new();
    let citizen = |folk, sex, pose: Pose| {
        let look = CitizenLook {
            folk,
            ..CitizenLook::colony(LifeStage::Adult, sex, Outfit::Tunic)
        };
        art.citizen_frames(look, pose)
    };
    let raider = |folk, outfit| {
        let look = CitizenLook {
            folk,
            ..CitizenLook::colony(LifeStage::Adult, Sex::Male, outfit)
        };
        let strip = raider_strip(&art, look);
        let n = super::raider_strip_len();
        let f = frames_of(&strip, art.sprite_px(), n);
        (
            f[raider_start(Pose::Walk)..raider_start(Pose::Walk) + 4].to_vec(),
            f[raider_start(Pose::Fight)..raider_start(Pose::Fight) + 2].to_vec(),
        )
    };
    let walkers = [
        citizen(Folk::Men, Sex::Female, Pose::Walk),
        citizen(Folk::Dwarf, Sex::Male, Pose::Walk),
        citizen(Folk::Elf, Sex::Female, Pose::Walk),
    ];
    let (rw1, rf1) = raider(Folk::Orc, Outfit::Leather);
    let (rw2, _) = raider(Folk::Goblin, Outfit::Mail);
    let animals: Vec<Vec<Vec<u8>>> = [Species::Fernstag, Species::Burrowhop, Species::Tuskhog]
        .iter()
        .map(|&s| frames_of(&animal_strip(&art, s, false), 32, 7))
        .collect();
    let beast_look = MonsterLook::every()
        .into_iter()
        .find(|l| l.side() == 64 && !l.forgotten)
        .unwrap();
    let beast = frames_of(&monster_strip(&art, beast_look), 64, 10);
    let px = art.sprite_px();
    let shots: Vec<Canvas> = (0..16)
        .map(|t| {
            let mut c = Canvas::new(2 * 240, 2 * 100);
            let mut at = 4;
            for (i, w) in walkers.iter().enumerate() {
                c.blit((at, 2 * 36), &w[(t + i) % w.len()], px, 2, i == 1);
                at += px * 2 + 4;
            }
            c.blit((at, 2 * 36), &rw1[t % 4], px, 2, true);
            at += px * 2 + 4;
            c.blit((at, 2 * 36), &rf1[(t / 2) % 2], px, 2, true);
            at += px * 2 + 4;
            c.blit((at, 2 * 36), &rw2[(t + 2) % 4], px, 2, false);
            at += px * 2 + 4;
            for (i, a) in animals.iter().enumerate() {
                let f = if t % 8 < 4 {
                    (t + i) % 4
                } else {
                    4 + (t / 2 + i) % 3
                };
                c.blit((at, 2 * 36), &a[f], 32, 2, i == 2);
                at += 32 * 2 + 2;
            }
            c.blit((4, 2 * 100 - 2 * 64 - 2), &beast[(t / 2) % 4], 64, 2, false);
            c.blit(
                (200, 2 * 100 - 2 * 64 - 2),
                &beast[7 + (t / 2) % 3],
                64,
                2,
                true,
            );
            c
        })
        .collect();
    super::preview::gif(&out.join("everyone.gif"), &shots, 14);
}

/// A tile of furniture on grass as the map draws it, for review.
fn tile_of(piece: sim::Furniture) -> Vec<u8> {
    let mut f = vec![0u8; 32 * 32 * 4];
    for py in 0..32 {
        for px in 0..32 {
            let part = Part::of(piece, Pos::new(8, 8, 0)).find(|(p, _)| *p == Pos::new(8, 8, 0));
            let dots = part.and_then(|(_, part)| from_above(part, sim::material::WOOD));
            let dot = dots.and_then(|d| d[(py * 32 + px) as usize]);
            if let Some(c) = dot.map(|d| d.c) {
                let i = (py as usize * 32 + px as usize) * 4;
                f[i..i + 3].copy_from_slice(&c);
                f[i + 3] = 255;
            }
        }
    }
    f
}

#[test]
#[ignore]
fn dump_furniture() {
    let out = out_dir();
    let art = Baked::new();
    let look = CitizenLook {
        folk: Folk::Men,
        ..CitizenLook::colony(LifeStage::Adult, Sex::Female, Outfit::Tunic)
    };
    let sit = art.citizen_frames(look, Pose::Sit);
    let craft = art.citizen_frames(look, Pose::Craft);
    let mut c = Canvas::new(32 * 6 * 4, 32 * 6 * 2);
    let pieces = [
        sim::Furniture::Chair,
        sim::Furniture::Table,
        sim::Furniture::Bed,
    ];
    for (i, p) in pieces.iter().enumerate() {
        c.blit((i * 192, 0), &tile_of(*p), 32, 6, false);
    }
    c.blit((3 * 192, 0), &craft[0], 32, 6, false);
    // a chair beside a table with a sitter, as the map lays them out
    c.blit((0, 192), &tile_of(sim::Furniture::Chair), 32, 6, false);
    c.blit((0, 192), &sit[0], 32, 6, false);
    c.blit((192, 192), &tile_of(sim::Furniture::Table), 32, 6, false);
    c.blit((384, 192), &tile_of(sim::Furniture::Table), 32, 6, false);
    c.blit((576, 192), &tile_of(sim::Furniture::Chair), 32, 6, false);
    c.blit((576, 192), &sit[1], 32, 6, true);
    c.save(&out.join("furniture_now_6x.png"));
}

/// Every folk, men above and women below, standing, adult, at one size.
#[test]
#[ignore]
fn dump_folk() {
    let out = out_dir();
    let art = Baked::new();
    let name = std::env::var("I135_NAME").unwrap_or_else(|_| "folk_v2".into());
    for zoom in [1, 4, 8] {
        let rows: Vec<Vec<Vec<u8>>> = [Sex::Male, Sex::Female]
            .iter()
            .map(|&sex| {
                Folk::ALL
                    .iter()
                    .map(|&folk| {
                        art.citizen_frames(
                            CitizenLook {
                                folk,
                                ..CitizenLook::colony(LifeStage::Adult, sex, Outfit::Tunic)
                            },
                            Pose::Idle,
                        )[0]
                        .clone()
                    })
                    .collect()
            })
            .collect();
        sheet(&rows, art.sprite_px(), zoom).save(&out.join(format!("{name}_{zoom}x.png")));
    }
}

/// The baked creature art in images and bytes, before (one image each) and
/// after (a strip each): `cargo test ... baked_sizes -- --ignored --nocapture`.
#[test]
#[ignore]
fn baked_sizes() {
    let sprite = 32 * 32 * 4;
    let looks = MonsterLook::every();
    let mono: usize = looks.iter().map(|l| l.side() * l.side() * 4).sum();
    let strips: usize = looks
        .iter()
        .map(|l| l.side() * l.side() * 4 * CreaturePose::strip_len(true))
        .sum();
    let raiders = 18;
    let animals = Species::EVERY.len() * 2;
    println!("monster looks {} ({} B one each)", looks.len(), mono);
    println!("monster strips {} images ({} B)", looks.len(), strips);
    println!(
        "raiders {raiders} singles ({} B) -> {raiders} strips of {} frames ({} B)",
        raiders * sprite,
        super::raider_strip_len(),
        raiders * sprite * super::raider_strip_len()
    );
    println!(
        "animals {animals} singles ({} B) -> {animals} strips of {} frames ({} B)",
        animals * sprite,
        CreaturePose::strip_len(false),
        animals * sprite * CreaturePose::strip_len(false)
    );
}

#[test]
#[ignore]
fn dump_people() {
    let out = out_dir();
    let art = Baked::new();
    let idle = |folk, stage, sex, outfit, facing| {
        let look = CitizenLook {
            folk,
            facing,
            ..CitizenLook::colony(stage, sex, outfit)
        };
        art.citizen_frames(look, Pose::Idle).remove(0)
    };
    // Every folk and sex across, from the front, the side and the back.
    let rows: Vec<Vec<Vec<u8>>> = Facing::ALL
        .into_iter()
        .flat_map(|facing| {
            [Sex::Female, Sex::Male].map(|sex| {
                Folk::ALL
                    .map(|folk| idle(folk, LifeStage::Adult, sex, Outfit::Tunic, facing))
                    .to_vec()
            })
        })
        .collect();
    sheet(&rows, 32, 6).save(&out.join("folk.png"));
    let rows: Vec<Vec<Vec<u8>>> = Facing::ALL
        .into_iter()
        .flat_map(|facing| {
            [LifeStage::Child, LifeStage::Elder, LifeStage::Baby].map(|stage| {
                Folk::ALL
                    .map(|folk| idle(folk, stage, Sex::Female, Outfit::Apron, facing))
                    .to_vec()
            })
        })
        .collect();
    sheet(&rows, 32, 4).save(&out.join("stages.png"));
    let rows: Vec<Vec<Vec<u8>>> = Facing::ALL
        .into_iter()
        .flat_map(|facing| {
            [Outfit::Coat, Outfit::Leather, Outfit::Mail, Outfit::Plate].map(|outfit| {
                Folk::ALL
                    .map(|folk| idle(folk, LifeStage::Adult, Sex::Male, outfit, facing))
                    .to_vec()
            })
        })
        .collect();
    sheet(&rows, 32, 4).save(&out.join("outfits.png"));
    let walks: Vec<Vec<Vec<u8>>> = Folk::ALL
        .into_iter()
        .map(|folk| {
            Facing::ALL
                .into_iter()
                .flat_map(|facing| {
                    let look = CitizenLook {
                        folk,
                        facing,
                        ..CitizenLook::colony(LifeStage::Adult, Sex::Male, Outfit::Tunic)
                    };
                    art.citizen_frames(look, Pose::Walk)
                })
                .collect()
        })
        .collect();
    sheet(&walks, 32, 4).save(&out.join("walk.png"));
    for (folk, row) in Folk::ALL.into_iter().zip(&walks) {
        let n = row.len() / 3;
        for (i, facing) in Facing::ALL.into_iter().enumerate() {
            let order: Vec<usize> = (i * n..(i + 1) * n).collect();
            let name = format!("walk_{folk:?}_{facing:?}.gif").to_lowercase();
            cycle_gif(&out, &name, row, 32, &order);
        }
    }
    for facing in Facing::ALL {
        let rows: Vec<Vec<Vec<u8>>> = Pose::ALL
            .into_iter()
            .map(|pose| {
                [Folk::Men, Folk::Dwarf, Folk::Orc]
                    .into_iter()
                    .flat_map(|folk| {
                        let look = CitizenLook {
                            folk,
                            facing,
                            ..CitizenLook::colony(LifeStage::Adult, Sex::Male, Outfit::Tunic)
                        };
                        art.citizen_frames(look, pose)
                    })
                    .collect()
            })
            .collect();
        let name = format!("poses_{facing:?}.png").to_lowercase();
        sheet(&rows, 32, 4).save(&out.join(name));
    }
}

/// Real people of a made-up world: each folk and sex from each side, a
/// family, and then one thing changed at a time.
#[test]
#[ignore]
fn dump_looks() {
    use super::{Hurt, Kit};
    use sim::{Beard, FaceMark, HairStyle, Looks, material as m};
    let out = out_dir();
    let art = Baked::new();
    let people = &sim::Register::every_folk_for_tests(7);
    let n = people.len() as sim::PersonId;
    let draw = &|look: CitizenLook, facing| {
        art.citizen_frames(CitizenLook { facing, ..look }, Pose::Idle)
            .remove(0)
    };
    let person = &|id| {
        let p = people.get(id);
        let looks = Looks::of(people, id);
        let outfit = match looks.dress {
            sim::Dress::Tunic => Outfit::Tunic,
            sim::Dress::Apron => Outfit::Apron,
            sim::Dress::Coat => Outfit::Coat,
        };
        CitizenLook {
            folk: p.folk,
            looks,
            ..CitizenLook::colony(p.stage(people.year), p.sex, outfit)
        }
    };
    let sides = [Facing::Front, Facing::Side, Facing::Back];
    // Two grown people of each folk and sex.
    let rows: Vec<Vec<Vec<u8>>> = Folk::ALL
        .into_iter()
        .map(|folk| {
            [Sex::Female, Sex::Male]
                .into_iter()
                .flat_map(|sex| {
                    (0..n)
                        .rev()
                        .filter(move |&id| {
                            let p = people.get(id);
                            (p.folk, p.sex) == (folk, sex)
                                && p.gone.is_none()
                                && p.stage(people.year) == LifeStage::Adult
                        })
                        .take(2)
                        .flat_map(|id| sides.map(|s| draw(person(id), s)))
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .collect();
    sheet(&rows, 32, 4).save(&out.join("people.png"));
    // A family of each folk: the parents, then the children.
    let mut folks = std::collections::BTreeSet::new();
    let rows: Vec<Vec<Vec<u8>>> = (0..n)
        .rev()
        .filter(|&id| people.get(id).sex == Sex::Female && people.children(id).count() >= 3)
        .filter_map(|id| {
            let mut all = vec![id, people.get(people.children(id).next()?).father?];
            all.extend(people.children(id).take(4));
            let young = people.get(all[0]).stage(people.year) == LifeStage::Adult;
            (young && folks.insert(people.get(id).folk as usize)).then_some(all)
        })
        .take(9)
        .map(|all| {
            all.into_iter()
                .flat_map(|id| {
                    let mut look = person(id);
                    look.stage = look.stage.max(LifeStage::Child);
                    [Facing::Front, Facing::Side].map(|s| draw(look, s))
                })
                .collect()
        })
        .collect();
    sheet(&rows, 32, 4).save(&out.join("family.png"));

    let plain = |folk, sex| CitizenLook {
        folk,
        ..CitizenLook::colony(LifeStage::Adult, sex, Outfit::Tunic)
    };
    let changes: [fn(&mut Looks); 11] = [
        |_| (),
        |l| l.girth = -1,
        |l| l.girth = 1,
        |l| l.height = -1,
        |l| l.height = 1,
        |l| l.strength = -1,
        |l| l.strength = 1,
        |l| l.toughness = -1,
        |l| l.toughness = 1,
        |l| l.presence = -1,
        |l| l.presence = 1,
    ];
    let mut rows = Vec::new();
    for folk in [Folk::Men, Folk::Dwarf, Folk::Elf, Folk::Orc, Folk::Goblin] {
        for facing in [Facing::Front, Facing::Side] {
            rows.push(
                changes
                    .iter()
                    .map(|change| {
                        let mut look = plain(folk, Sex::Male);
                        change(&mut look.looks);
                        draw(look, facing)
                    })
                    .collect(),
            );
        }
    }
    sheet(&rows, 32, 4).save(&out.join("builds.png"));

    // The heaviest thing held, on the thinnest and the broadest.
    let mut rows = Vec::new();
    for folk in Folk::ALL {
        for size in [-1, 1] {
            let mut look = plain(folk, if size < 0 { Sex::Female } else { Sex::Male });
            (look.looks.girth, look.looks.height) = (size, -size);
            (look.looks.strength, look.looks.toughness) = (size, size);
            let swing = |facing| art.citizen_frames(CitizenLook { facing, ..look }, Pose::Smash);
            rows.push(sides.into_iter().flat_map(swing).collect());
        }
    }
    sheet(&rows, 32, 4).save(&out.join("hammer.png"));

    let mut rows = Vec::new();
    for sex in [Sex::Female, Sex::Male] {
        for facing in sides {
            rows.push(
                HairStyle::ALL
                    .into_iter()
                    .map(|style| {
                        let mut look = plain(Folk::Men, sex);
                        look.looks.style = style;
                        look.looks.hair = sim::Hair::Auburn;
                        draw(look, facing)
                    })
                    .collect::<Vec<_>>(),
            );
        }
    }
    for folk in [Folk::Men, Folk::Dwarf] {
        for facing in sides {
            rows.push(
                Beard::ALL
                    .into_iter()
                    .map(|beard| {
                        let mut look = plain(folk, Sex::Male);
                        look.looks.beard = beard;
                        look.looks.hair = sim::Hair::Sandy;
                        draw(look, facing)
                    })
                    .collect(),
            );
        }
    }
    for facing in sides {
        rows.push(
            (0..3u8)
                .map(|ears| {
                    let mut look = plain(Folk::Elf, Sex::Male);
                    look.looks.ears_lost = ears;
                    draw(look, facing)
                })
                .chain([FaceMark::HeavyBrows, FaceMark::Birthmark].map(|mark| {
                    let mut look = plain(Folk::Men, Sex::Male);
                    look.looks.marks[0] = Some(mark);
                    draw(look, facing)
                }))
                .collect(),
        );
    }
    sheet(&rows, 32, 4).save(&out.join("hair.png"));

    let whole = |m| Kit {
        helm: Some(m),
        mail: Some(m),
        greaves: Some(m),
        shield: Some(m),
        ..Kit::default()
    };
    let mut rows = Vec::new();
    for facing in sides {
        let mut row = Vec::new();
        for kit in [
            Kit {
                helm: Some(m::IRON_BAR),
                ..Kit::default()
            },
            Kit {
                mail: Some(m::IRON_BAR),
                ..Kit::default()
            },
            Kit {
                greaves: Some(m::IRON_BAR),
                ..Kit::default()
            },
            Kit {
                shield: Some(m::PLANKS),
                ..Kit::default()
            },
            whole(m::IRON_BAR),
            whole(m::COPPER_BAR),
        ] {
            row.push(draw(
                CitizenLook {
                    kit,
                    ..plain(Folk::Men, Sex::Female)
                },
                facing,
            ));
        }
        for folk in [Folk::Dwarf, Folk::Orc, Folk::Elf, Folk::StagWildblood] {
            row.push(draw(
                CitizenLook {
                    kit: whole(m::IRON_BAR),
                    ..plain(folk, Sex::Male)
                },
                facing,
            ));
        }
        rows.push(row);
        rows.push(
            (0..4)
                .flat_map(|part| {
                    let kinds: &[Hurt] = match part {
                        0 | 1 => &[Hurt::Cut, Hurt::Burn, Hurt::Dressed],
                        _ => &[Hurt::Cut, Hurt::Dressed],
                    };
                    kinds.iter().map(move |&hurt| {
                        let mut hurts = [Hurt::None; 4];
                        hurts[part] = hurt;
                        hurts
                    })
                })
                .map(|hurts| {
                    draw(
                        CitizenLook {
                            hurts,
                            ..plain(Folk::Men, Sex::Male)
                        },
                        facing,
                    )
                })
                .collect(),
        );
    }
    sheet(&rows, 32, 4).save(&out.join("arms.png"));

    // Side faces close up.
    let rows: Vec<Vec<Vec<u8>>> = [Folk::Dwarf, Folk::Elf, Folk::HalfElf, Folk::Men]
        .into_iter()
        .chain([Folk::BoarWildblood, Folk::Goblin])
        .map(|folk| {
            (0..n)
                .rev()
                .filter(|&id| {
                    let p = people.get(id);
                    p.folk == folk && p.gone.is_none() && p.stage(people.year) >= LifeStage::Child
                })
                .take(7)
                .map(|id| draw(person(id), Facing::Side))
                .collect()
        })
        .collect();
    sheet(&rows, 32, 8).save(&out.join("sides.png"));

    // Dark hair on a pale face shows at once whether both eyes do.
    let dark: Vec<_> = (0..n)
        .rev()
        .filter(|&id| {
            let p = people.get(id);
            matches!(person(id).looks.hair, sim::Hair::Black)
                && p.gone.is_none()
                && p.stage(people.year) >= LifeStage::Child
        })
        .take(35)
        .map(|id| draw(person(id), Facing::Front))
        .collect();
    let rows: Vec<_> = dark.chunks(7).map(<[_]>::to_vec).collect();
    sheet(&rows, 32, 8).save(&out.join("fronts.png"));

    dump_portraits(&out, people, person, &whole);
}

/// The large drawings of the page: two grown people of each folk and sex,
/// the young and the old, then hair, marks, wounds and armour.
fn dump_portraits(
    out: &Path,
    people: &sim::Register,
    person: &dyn Fn(sim::PersonId) -> CitizenLook,
    whole: &dyn Fn(sim::MaterialId) -> super::Kit,
) {
    use super::Hurt;
    use super::body::portrait::{HIGH, WIDE, portrait};
    use sim::{Beard, Eyes, Face, FaceMark, HairStyle, Nose, material as m};
    // The sheet takes squares: a portrait stands in the middle of one.
    let tile = |look: CitizenLook| {
        let mut out = vec![0u8; WIDE * WIDE * 4];
        for (i, c) in portrait(look).into_iter().enumerate() {
            let at = i + (WIDE - HIGH) / 2 * WIDE;
            out[at * 4..at * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
        out
    };
    let n = people.len() as sim::PersonId;
    let of = |folk, sex, stage, k: usize| {
        (0..n)
            .rev()
            .filter(|&id| {
                let p = people.get(id);
                (p.folk, p.sex) == (folk, sex) && p.gone.is_none() && p.stage(people.year) == stage
            })
            .take(k)
            .map(|id| tile(person(id)))
            .collect::<Vec<_>>()
    };
    let rows: Vec<_> = Folk::ALL
        .into_iter()
        .map(|folk| {
            [Sex::Female, Sex::Male]
                .into_iter()
                .flat_map(|sex| of(folk, sex, LifeStage::Adult, 2))
                .collect()
        })
        .collect();
    sheet(&rows, WIDE, 3).save(&out.join("portraits.png"));
    let rows: Vec<_> = [LifeStage::Baby, LifeStage::Child, LifeStage::Elder]
        .into_iter()
        .map(|stage| {
            [Folk::Men, Folk::Dwarf, Folk::Elf, Folk::Orc, Folk::Goblin]
                .into_iter()
                .flat_map(|folk| of(folk, Sex::Female, stage, 1))
                .collect()
        })
        .collect();
    sheet(&rows, WIDE, 3).save(&out.join("portraits_ages.png"));

    let base = |sex| CitizenLook::colony(LifeStage::Adult, sex, Outfit::Tunic);
    let with = |sex, change: &dyn Fn(&mut CitizenLook)| {
        let mut look = base(sex);
        look.looks.hair = sim::Hair::Auburn;
        change(&mut look);
        tile(look)
    };
    let mut all = Vec::new();
    for style in HairStyle::ALL {
        all.push(with(Sex::Female, &|l| l.looks.style = style));
    }
    for beard in Beard::ALL {
        all.push(with(Sex::Male, &|l| l.looks.beard = beard));
    }
    for eyes in Eyes::ALL {
        all.push(with(Sex::Female, &|l| l.looks.eyes = eyes));
    }
    for nose in Nose::ALL {
        all.push(with(Sex::Male, &|l| l.looks.nose = nose));
    }
    for face in Face::ALL {
        all.push(with(Sex::Female, &|l| l.looks.face = face));
    }
    for mark in FaceMark::ALL {
        all.push(with(Sex::Female, &|l| l.looks.marks[0] = Some(mark)));
    }
    for part in 0..4 {
        for hurt in [Hurt::Cut, Hurt::Burn, Hurt::Dressed] {
            all.push(with(Sex::Male, &|l| l.hurts[part] = hurt));
        }
    }
    for metal in [m::IRON_BAR, m::COPPER_BAR] {
        all.push(with(Sex::Male, &|l| l.kit = whole(metal)));
    }
    all.push(with(Sex::Male, &|l| {
        l.folk = Folk::Elf;
        l.looks.ears_lost = 1;
    }));
    let rows: Vec<_> = all.chunks(7).map(<[_]>::to_vec).collect();
    sheet(&rows, WIDE, 3).save(&out.join("portraits_parts.png"));
}

/// People in each piece of jewellery, plain and with a gem, and portraits,
/// to `$JEWEL_OUT/people.png`.
#[test]
#[ignore = "writes pictures to $JEWEL_OUT"]
fn dump_jewellery_worn() {
    use super::{Jewel, Jewels, Kit};
    use sim::material as m;
    let out = std::path::PathBuf::from(std::env::var("JEWEL_OUT").expect("set JEWEL_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let art = Baked::new();
    let none = Jewels::default();
    let mut looks = vec![none];
    for (metal, gem) in [
        (m::SILVER, None),
        (m::GOLD, None),
        (m::SYLUVEL, None),
        (m::GOLD, Some(m::cut_of(m::RUBY, 2))),
        (m::SILVER, Some(m::cut_of(m::SAPPHIRE, 2))),
    ] {
        let j = Some(Jewel { metal, gem });
        looks.push(Jewels { ring: j, ..none });
        looks.push(Jewels { amulet: j, ..none });
        looks.push(Jewels {
            crown: j,
            amulet: j,
            ring: j,
        });
    }
    let person = |folk, sex, jewels| CitizenLook {
        folk,
        kit: Kit {
            jewels,
            ..Kit::default()
        },
        ..CitizenLook::colony(LifeStage::Adult, sex, Outfit::Tunic)
    };
    let mut rows = Vec::new();
    for facing in [Facing::Front, Facing::Side, Facing::Back] {
        for (folk, sex) in [(Folk::Men, Sex::Female), (Folk::Dwarf, Sex::Male)] {
            let row = looks.iter().map(|&j| {
                let look = CitizenLook {
                    facing,
                    ..person(folk, sex, j)
                };
                art.citizen_frames(look, Pose::Idle).remove(0)
            });
            rows.push(row.collect());
        }
    }
    sheet(&rows, 32, 3).save(&out.join("people.png"));
    use crate::render::body::portrait::{WIDE, portrait};
    let rows: Vec<Vec<Vec<u8>>> = [(Folk::Men, Sex::Female), (Folk::StagWildblood, Sex::Male)]
        .into_iter()
        .map(|(folk, sex)| {
            [0, 6, 9, 12, 15]
                .into_iter()
                .map(|i| {
                    let look = person(folk, sex, looks[i]);
                    let px = portrait(look);
                    let mut px: Vec<u8> = px.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
                    px.resize(WIDE * WIDE * 4, 0);
                    px
                })
                .collect()
        })
        .collect();
    sheet(&rows, WIDE, 2).save(&out.join("portraits.png"));
}

/// Each folk in usual and in winter clothes, and the portraits, to
/// `$WINTER_OUT`.
#[test]
#[ignore = "writes pictures to $WINTER_OUT"]
fn dump_winter() {
    use super::Kit;
    use crate::render::body::portrait::{WIDE, portrait};
    use sim::{Looks, material as m};
    let out = std::path::PathBuf::from(std::env::var("WINTER_OUT").expect("set WINTER_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let art = Baked::new();
    let people = &sim::Register::every_folk_for_tests(7);
    let n = people.len() as sim::PersonId;
    let one = |folk, sex, stage| {
        let id = (0..n).rev().find(|&id| {
            let p = people.get(id);
            (p.folk, p.sex) == (folk, sex) && p.gone.is_none() && p.stage(people.year) == stage
        })?;
        let looks = Looks::of(people, id);
        let outfit = match looks.dress {
            sim::Dress::Tunic => Outfit::Tunic,
            sim::Dress::Apron => Outfit::Apron,
            sim::Dress::Coat => Outfit::Coat,
        };
        Some(CitizenLook {
            folk,
            looks,
            ..CitizenLook::colony(stage, sex, outfit)
        })
    };
    let pair = |look: CitizenLook| [false, true].map(|winter| CitizenLook { winter, ..look });
    let drawn = |look: CitizenLook, facing, pose| {
        art.citizen_frames(CitizenLook { facing, ..look }, pose)
            .remove(0)
    };
    let faced = |look: CitizenLook, pose| {
        let all = Facing::ALL.into_iter();
        all.flat_map(move |facing| pair(look).map(|l| drawn(l, facing, pose)))
            .collect::<Vec<_>>()
    };
    let grown = |sex| {
        let all = Folk::ALL.into_iter();
        all.filter_map(move |folk| one(folk, sex, LifeStage::Adult))
            .collect::<Vec<_>>()
    };
    let (women, men) = (grown(Sex::Female), grown(Sex::Male));
    let rows: Vec<Vec<_>> = women
        .iter()
        .zip(&men)
        .map(|(&a, &b)| [faced(a, Pose::Idle), faced(b, Pose::Idle)].concat())
        .collect();
    sheet(&rows, 32, 4).save(&out.join("people.png"));
    sheet(&rows, 32, 1).save(&out.join("people-small.png"));

    let whole = |metal| Kit {
        helm: Some(metal),
        mail: Some(metal),
        greaves: Some(metal),
        shield: Some(metal),
        ..Kit::default()
    };
    let mut rows = Vec::new();
    for folk in [Folk::Men, Folk::Dwarf, Folk::Elf, Folk::Orc] {
        let base = CitizenLook {
            folk,
            ..one(folk, Sex::Male, LifeStage::Adult).expect("a man")
        };
        let mail = Kit {
            mail: Some(m::IRON_BAR),
            ..Kit::default()
        };
        let armed = |kit| faced(CitizenLook { kit, ..base }, Pose::Idle);
        rows.push([armed(mail), armed(whole(m::IRON_BAR))].concat());
        let old = |outfit| faced(CitizenLook { outfit, ..base }, Pose::Idle);
        rows.push([old(Outfit::Leather), old(Outfit::Plate)].concat());
        rows.push([faced(base, Pose::Walk), faced(base, Pose::Sit)].concat());
        rows.push(
            [LifeStage::Child, LifeStage::Elder]
                .into_iter()
                .filter_map(|stage| one(folk, Sex::Female, stage))
                .flat_map(|look| faced(look, Pose::Idle))
                .collect(),
        );
    }
    sheet(&rows, 32, 4).save(&out.join("armour-and-ages.png"));

    let tile = |look: CitizenLook| {
        let px = portrait(look);
        let mut px: Vec<u8> = px.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
        px.resize(WIDE * WIDE * 4, 0);
        px
    };
    let all: Vec<_> = (women.iter().zip(&men).enumerate())
        .flat_map(|(i, (&a, &b))| pair(if i % 2 == 0 { a } else { b }))
        .map(tile)
        .collect();
    let rows: Vec<_> = all.chunks(6).map(<[_]>::to_vec).collect();
    sheet(&rows, WIDE, 2).save(&out.join("portraits.png"));
}
