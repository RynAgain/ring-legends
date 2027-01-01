//! What a person is like, hurt or wearing has to show in the drawing.

use crate::render::{Art, Baked, CitizenLook, Facing, Folk, Hurt, Kit, LifeStage, Outfit, Pose};
use sim::{Beard, Dye, Face, FaceMark, Hair, HairStyle, Looks, PersonId, Register, Sex, material};

fn plain(folk: Folk, sex: Sex) -> CitizenLook {
    CitizenLook {
        folk,
        ..CitizenLook::colony(LifeStage::Adult, sex, Outfit::Tunic)
    }
}

fn drawn(look: CitizenLook, facing: Facing) -> Vec<u8> {
    Baked::new()
        .citizen_frames(CitizenLook { facing, ..look }, Pose::Idle)
        .remove(0)
}

fn with(look: CitizenLook, change: impl Fn(&mut Looks)) -> CitizenLook {
    let mut look = look;
    change(&mut look.looks);
    look
}

type Change = (&'static str, fn(&mut Looks));

const BUILDS: [Change; 11] = [
    ("plain", |_| ()),
    ("lean", |l| l.girth = -1),
    ("stout", |l| l.girth = 1),
    ("short", |l| l.height = -1),
    ("tall", |l| l.height = 1),
    ("weak", |l| l.strength = -1),
    ("strong", |l| l.strength = 1),
    ("frail", |l| l.toughness = -1),
    ("tough", |l| l.toughness = 1),
    ("easy to overlook", |l| l.presence = -1),
    ("commanding", |l| l.presence = 1),
];

#[test]
fn every_build_of_every_folk_is_drawn_apart_from_every_side() {
    for folk in Folk::ALL {
        for facing in Facing::ALL {
            let all = BUILDS.map(|(_, change)| drawn(with(plain(folk, Sex::Male), change), facing));
            for (i, a) in all.iter().enumerate() {
                for (j, b) in all.iter().enumerate().skip(i + 1) {
                    let (a_is, b_is) = (BUILDS[i].0, BUILDS[j].0);
                    assert!(a != b, "{folk:?} {facing:?}: {a_is} and {b_is}");
                }
            }
        }
    }
}

#[test]
fn hair_skin_and_clothes_show_from_every_side() {
    let changes: [Change; 9] = [
        ("hair", |l| l.hair = Hair::Copper),
        ("greying", |l| l.grey = 1),
        ("grey", |l| l.grey = 2),
        ("white", |l| l.grey = 3),
        ("style", |l| l.style = HairStyle::Braid),
        ("skin", |l| l.skin = 4),
        ("cloth", |l| l.cloth = Dye::Ochre),
        ("trim", |l| l.trim = Dye::Red),
        ("face", |l| l.face = Face::Long),
    ];
    for folk in Folk::ALL {
        let base = with(plain(folk, Sex::Female), |l| {
            l.trim = Dye::Green;
            l.skin = 1;
        });
        for facing in Facing::ALL {
            let before = drawn(base, facing);
            for (what, change) in changes {
                let after = drawn(with(base, change), facing);
                assert!(before != after, "{folk:?} {facing:?}: {what}");
            }
        }
    }
}

#[test]
fn no_two_styles_or_beards_are_drawn_alike() {
    let apart = |all: Vec<Vec<u8>>| {
        for (i, a) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(a), "{i}");
        }
    };
    for facing in Facing::ALL {
        apart(
            HairStyle::ALL
                .map(|s| drawn(with(plain(Folk::Men, Sex::Female), |l| l.style = s), facing))
                .to_vec(),
        );
    }
    for folk in [Folk::Men, Folk::Dwarf] {
        for facing in [Facing::Front, Facing::Side] {
            apart(
                Beard::ALL
                    .map(|b| drawn(with(plain(folk, Sex::Male), |l| l.beard = b), facing))
                    .to_vec(),
            );
        }
    }
}

#[test]
fn an_ear_given_is_missing_from_every_side() {
    let base = plain(Folk::Elf, Sex::Male);
    for facing in Facing::ALL {
        let [both, one, none] = [0, 1, 2].map(|n| drawn(with(base, |l| l.ears_lost = n), facing));
        assert!(both != one, "{facing:?}");
        if facing != Facing::Side {
            assert!(one != none, "{facing:?}");
        }
    }
}

#[test]
fn a_mark_on_the_face_shows() {
    let base = plain(Folk::Men, Sex::Male);
    for facing in [Facing::Front, Facing::Side] {
        for mark in [FaceMark::HeavyBrows, FaceMark::Birthmark] {
            let marked = with(base, |l| l.marks[1] = Some(mark));
            assert!(drawn(base, facing) != drawn(marked, facing), "{mark:?}");
        }
    }
}

#[test]
fn wounds_bandages_and_armour_show() {
    let base = plain(Folk::Men, Sex::Male);
    for facing in Facing::ALL {
        let whole = drawn(base, facing);
        for part in 0..4 {
            if facing == Facing::Back && part == sim::BodyPart::Torso as usize {
                continue;
            }
            let hurt = |h| {
                let mut look = base;
                look.hurts[part] = h;
                drawn(look, facing)
            };
            let (cut, dressed) = (hurt(Hurt::Cut), hurt(Hurt::Dressed));
            assert!(whole != cut, "{facing:?} {part}");
            assert!(whole != dressed, "{facing:?} {part}");
            assert!(cut != dressed, "{facing:?} {part}");
        }
        let worn: Vec<Vec<u8>> = [material::IRON_BAR, material::COPPER_BAR]
            .into_iter()
            .flat_map(|m| {
                let kit = Kit::default();
                [
                    Kit {
                        helm: Some(m),
                        ..kit
                    },
                    Kit {
                        mail: Some(m),
                        ..kit
                    },
                    Kit {
                        greaves: Some(m),
                        ..kit
                    },
                    Kit {
                        shield: Some(m),
                        ..kit
                    },
                ]
            })
            .map(|kit| drawn(CitizenLook { kit, ..base }, facing))
            .collect();
        for (i, a) in worn.iter().enumerate() {
            assert!(*a != whole, "{facing:?} {i}");
            // A shield from the front is only its dark rim.
            assert!(!worn[i + 1..].contains(a), "{facing:?} {i}");
        }
    }
}

/// Folk are told by outline whatever the build: the same build on two
/// folk, and a build of one against the plain figure of another.
#[test]
fn folk_keep_their_own_outline_in_every_build() {
    let outline = |folk, facing, change: fn(&mut Looks)| -> Vec<bool> {
        drawn(with(plain(folk, Sex::Male), change), facing)
            .chunks(4)
            .map(|p| p[3] != 0)
            .collect()
    };
    for facing in Facing::ALL {
        let all: Vec<(Folk, Vec<Vec<bool>>)> = Folk::ALL
            .into_iter()
            .map(|folk| (folk, BUILDS.map(|(_, c)| outline(folk, facing, c)).to_vec()))
            .collect();
        for (i, (a, builds)) in all.iter().enumerate() {
            for (b, others) in &all[i + 1..] {
                for (k, x) in builds.iter().enumerate() {
                    for (l, y) in others.iter().enumerate() {
                        let apart = x.iter().zip(y).filter(|(x, y)| x != y).count();
                        assert!(
                            apart >= 10,
                            "{} {a:?} and {} {b:?} from the {facing:?}: {apart}",
                            BUILDS[k].0,
                            BUILDS[l].0
                        );
                    }
                }
            }
        }
    }
}

/// Strips are shared by [`CitizenLook::seen`], so it may drop nothing that
/// shows.
#[test]
fn what_is_dropped_from_a_look_does_not_show() {
    let people = Register::every_folk_for_tests(3);
    let mut shared = 0;
    for id in (0..people.len() as PersonId).step_by(97) {
        let p = people.get(id);
        for (i, facing) in Facing::ALL.into_iter().enumerate() {
            let mut look = CitizenLook {
                folk: p.folk,
                facing,
                looks: Looks::of(&people, id),
                ..CitizenLook::colony(
                    CitizenLook::STAGES[(id as usize / 97 + i) % 4],
                    p.sex,
                    Outfit::ALL[id as usize % Outfit::ALL.len()],
                )
            };
            look.hurts[id as usize % 4] = Hurt::Cut;
            if id % 3 == 0 {
                look.kit.helm = Some(material::IRON_BAR);
            }
            let seen = look.seen();
            shared += usize::from(seen != look);
            assert_eq!(seen, seen.seen());
            assert!(
                crate::render::citizen_strip(&Baked::new(), look)
                    == crate::render::citizen_strip(&Baked::new(), seen),
                "{look:?}"
            );
        }
    }
    assert!(shared > 0);
}
