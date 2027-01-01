//! Statues as small solid shapes: a figure on a plinth that looks south,
//! cut in one stone or metal. The folk show in their build and heads, the
//! deed in the pose and in what the hands hold.

use super::{Cube, Kit, Span, Stuff, UNIT};
use Stuff::{Carved, CarvedDark, CarvedLight};
use sim::{BeastKind, Folk, Likeness, Pose};

/// Top of the plinth.
const BASE: f32 = 4.0;
/// The middle of the tile, where a figure stands.
const MID: f32 = 16.0;

/// The highest a figure reaches.
const TOP: f32 = 30.0;
/// A person lower than this is raised to it.
const LOW: f32 = 27.0;

type At = (f32, f32, f32);

/// How a folk is built: heights of legs, trunk and head, and half the
/// breadth of the shoulders.
struct Build {
    legs: f32,
    trunk: f32,
    head: f32,
    half: f32,
}

fn build(folk: Folk) -> Build {
    let (legs, trunk, head, half) = match folk {
        Folk::Men => (7.5, 7.5, 5.0, 4.2),
        Folk::HalfElf => (8.5, 7.5, 4.8, 3.6),
        Folk::Elf => (9.5, 7.5, 4.6, 3.1),
        Folk::Dwarf => (3.5, 7.0, 5.6, 5.8),
        Folk::Orc => (6.0, 8.5, 5.4, 6.2),
        Folk::Goblin => (4.0, 5.0, 5.6, 3.2),
        Folk::StagWildblood => (7.0, 7.0, 4.8, 3.8),
        Folk::HareWildblood => (6.5, 6.0, 4.8, 3.4),
        Folk::BoarWildblood => (5.0, 7.5, 6.0, 6.0),
    };
    Build {
        legs: legs * 1.1,
        trunk: trunk * 1.1,
        head: head * 1.1,
        half,
    }
}

/// What a statue is drawn as before it is carved, in menus and plans.
pub(super) const PLAIN: Likeness = Likeness::Person(Folk::Men, Pose::Leading);

pub(super) fn statue(k: &mut Kit, shows: Likeness) {
    // The plinth is the darker, so that the figure stands out from it.
    let (x, y) = match shows {
        Likeness::Fight(..) => ((3.5, 28.5), (7.0, 26.5)),
        _ => ((7.0, 25.0), (8.5, 25.5)),
    };
    k.cube(CarvedDark, x, y, (0.0, 1.5)).cube(
        CarvedDark,
        (x.0 + 1.0, x.1 - 1.0),
        (y.0 + 1.0, y.1 - 1.0),
        (1.5, BASE),
    );
    let mut figure = Kit::default();
    match shows {
        Likeness::Person(folk, pose) => {
            person(&mut figure, folk, pose);
            // A low figure stands on a block, or its plinth hides it.
            let lift = LOW - figure.0.iter().map(|c| c.hi[2]).fold(BASE, f32::max);
            if lift > 0.0 {
                for c in &mut figure.0 {
                    c.lo[2] += lift;
                    c.hi[2] += lift;
                }
                k.cube(CarvedDark, (9.5, 22.5), (11.0, 24.6), (BASE, BASE + lift));
            }
        }
        Likeness::Beast(kind) => {
            beast(&mut figure, kind);
            // As tall as the tile allows.
            let top = figure.0.iter().map(|c| c.hi[2]).fold(BASE, f32::max);
            for c in &mut figure.0 {
                for z in [&mut c.lo[2], &mut c.hi[2]] {
                    *z = (BASE + (*z - BASE) * (TOP - BASE) / (top - BASE)).min(TOP);
                }
            }
        }
        Likeness::Fight(folk, kind) => {
            let mut other = Kit::default();
            person(&mut figure, folk, Pose::Fighting);
            beast(&mut other, kind);
            // The beast rears behind, in the deeper tone.
            for c in &mut other.0 {
                c.stuff = match c.stuff {
                    CarvedLight => Carved,
                    _ => CarvedDark,
                };
            }
            shrink(&mut figure, 0.72, (8.5, 19.0));
            shrink(&mut other, 0.8, (20.5, 12.0));
            figure.0.append(&mut other.0);
        }
    }
    k.0.append(&mut figure.0);
}

/// The figure lying on its back on the ground, without a plinth.
pub(super) fn lying(k: &mut Kit) {
    let mut figure = Kit::default();
    person(&mut figure, Folk::Men, Pose::Ruling);
    k.cube(CarvedDark, (9.5, 22.5), (26.0, 28.5), (0.0, 7.0));
    for c in figure.0 {
        let along = |z: f32| 26.0 - (z - BASE);
        let up = |y: f32| (y - 8.0) * 0.8;
        k.0.push(Cube {
            lo: [c.lo[0], along(c.hi[2]), up(c.lo[1]).max(0.0)],
            hi: [c.hi[0], along(c.lo[2]), up(c.hi[1]).max(0.5)],
            ..c
        });
    }
}

#[cfg(test)]
pub(super) fn every() -> Vec<Likeness> {
    let people = (Folk::ALL.into_iter())
        .flat_map(|f| Pose::ALL.into_iter().map(move |p| Likeness::Person(f, p)));
    let kinds = || BeastKind::ALL.into_iter().chain([BeastKind::Demon]);
    let beasts = kinds().map(Likeness::Beast);
    let fights = (Folk::ALL.into_iter()).flat_map(|f| kinds().map(move |b| Likeness::Fight(f, b)));
    people.chain(beasts).chain(fights).collect()
}

/// Draws the figure smaller, its middle over `x`, `y`.
fn shrink(k: &mut Kit, by: f32, (x, y): (f32, f32)) {
    for c in &mut k.0 {
        for end in [&mut c.lo, &mut c.hi] {
            end[0] = (x + (end[0] - MID) * by).clamp(0.0, UNIT);
            end[1] = (y + (end[1] - MID) * by).clamp(0.0, UNIT);
            end[2] = BASE + (end[2] - BASE) * by;
        }
    }
}

impl Kit {
    /// A limb, blade or neck from `a` to `b`, `r` thick either way.
    fn limb(&mut self, stuff: Stuff, a: At, b: At, r: f32) -> &mut Kit {
        let (dx, dy, dz) = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
        let long = dx.abs().max(dy.abs()).max(dz.abs());
        let straight = [dx, dy, dz].iter().filter(|d| d.abs() > 0.1).count() < 2;
        let steps = if straight {
            1
        } else {
            (long / (1.6 * r)).ceil().max(1.0) as i32
        };
        for i in 0..steps {
            let (s, t) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
            let span = |a: f32, d: f32| {
                let (p, q) = (a + d * s, a + d * t);
                (p.min(q) - r, p.max(q) + r)
            };
            let z = span(a.2, dz);
            let z = (z.0.max(BASE), z.1.min(30.0));
            self.cube(stuff, span(a.0, dx), span(a.1, dy), z);
        }
        self
    }
}

fn person(k: &mut Kit, folk: Folk, pose: Pose) {
    let b = build(folk);
    let kneels = pose == Pose::Mourned;
    let robed = matches!(pose, Pose::Ruling | Pose::Reading);
    let legs = if kneels { b.legs * 0.5 } else { b.legs };
    let hip = BASE + legs;
    let neck = hip + b.trunk;
    let w = b.half;
    let shoulder = neck - 1.4;
    let (left, right) = (MID - w - 1.0, MID + w + 1.0);

    if kneels {
        // One knee down, the other foot before it.
        k.cube(CarvedDark, (MID - w, MID), (14.0, 22.5), (BASE, BASE + 2.4))
            .cube(
                Carved,
                (MID + 0.3, MID + w),
                (18.0, 21.0),
                (BASE, hip + 0.6),
            )
            .cube(
                Carved,
                (MID + 0.3, MID + w),
                (14.0, 21.0),
                (hip - 2.0, hip + 0.6),
            );
    } else if robed {
        let hem = if pose == Pose::Reading { 1.0 } else { 0.6 };
        k.cube(
            Carved,
            (MID - w - hem, MID + w + hem),
            (12.5, 19.5),
            (BASE, hip),
        )
        .cube(
            CarvedDark,
            (MID - 0.5, MID + 0.5),
            (19.5, 20.0),
            (BASE, hip),
        );
    } else {
        let apart = if pose == Pose::Fighting { 1.4 } else { 0.5 };
        for (x, y) in [(MID - w - 0.4, 0.0), (MID + apart, 1.5)] {
            let x = (x, x + w + 0.4 - apart);
            k.cube(Carved, x, (14.0 + y, 17.5 + y), (BASE, hip)).cube(
                CarvedDark,
                x,
                (14.0 + y, 19.0 + y),
                (BASE, BASE + 1.8),
            );
        }
    }
    // The trunk, a belt and the shoulders.
    k.cube(Carved, (MID - w, MID + w), (13.0, 18.6), (hip, neck))
        .cube(
            CarvedDark,
            (MID - w - 0.2, MID + w + 0.2),
            (12.8, 18.9),
            (hip, hip + 1.3),
        )
        .cube(
            CarvedLight,
            (MID - w - 1.0, MID + w + 1.0),
            (13.2, 18.2),
            (neck - 2.2, neck),
        );
    let bowed = if kneels { 2.6 } else { 0.0 };
    let low = if kneels { 1.4 } else { 0.0 };
    head(k, folk, &b, neck - low, 15.8 + bowed);

    let up = neck + b.head;
    match pose {
        Pose::Fighting => {
            // A sword held high and out, a shield before the body.
            let hand = (right + 3.0, 17.0, (neck + 3.5).min(25.0));
            k.limb(Carved, (right, 16.0, shoulder), hand, 1.3)
                .limb(CarvedLight, hand, (hand.0 + 2.6, 17.0, 30.0), 0.8)
                .cube(
                    CarvedDark,
                    (hand.0 - 2.2, hand.0 + 2.2),
                    (16.2, 17.8),
                    (hand.2 + 0.8, hand.2 + 1.9),
                )
                .limb(
                    Carved,
                    (left, 16.0, shoulder),
                    (left - 1.0, 20.0, hip + 2.0),
                    1.3,
                )
                .cube(
                    CarvedDark,
                    (left - 3.2, left + 3.4),
                    (20.5, 21.8),
                    (hip - 2.5, neck - 0.5),
                )
                .cube(
                    CarvedLight,
                    (left - 1.0, left + 1.2),
                    (21.8, 22.8),
                    (hip + 0.2, neck - 3.2),
                );
        }
        Pose::Ruling => {
            crown(k, &b, up);
            let hand = (right + 1.2, 19.5, hip + 3.0);
            k.limb(Carved, (right, 16.0, shoulder), hand, 1.3)
                .limb(
                    CarvedLight,
                    (hand.0, 20.0, BASE + 1.0),
                    (hand.0, 20.0, neck + 1.0),
                    0.7,
                )
                .cube(
                    CarvedLight,
                    (hand.0 - 1.7, hand.0 + 1.7),
                    (18.3, 21.7),
                    (neck + 1.0, neck + 4.2),
                )
                .limb(
                    Carved,
                    (left, 16.0, shoulder),
                    (left - 0.4, 18.0, hip + 0.5),
                    1.3,
                )
                // The cloak falls behind and wider than the back.
                .cube(
                    CarvedDark,
                    (MID - w - 2.2, MID + w + 2.2),
                    (9.5, 12.4),
                    (BASE, neck),
                );
        }
        Pose::Reading => {
            let page = hip + b.trunk * 0.3;
            for side in [-1.0, 1.0] {
                let x = MID + side * (w + 1.0);
                k.limb(
                    Carved,
                    (x, 16.0, shoulder),
                    (MID + side * 3.0, 20.5, page),
                    1.3,
                );
                let (near, far) = (MID + side * 0.3, MID + side * 4.0);
                let span = (near.min(far), near.max(far));
                k.cube(CarvedLight, span, (20.4, 24.4), (page + 0.8, page + 2.0))
                    .cube(CarvedDark, span, (20.0, 25.0), (page - 0.4, page + 0.8));
            }
        }
        Pose::Making => {
            // A hammer over an anvil at the feet.
            let hand = (right + 1.0, 20.0, neck - 1.0);
            k.limb(Carved, (right, 16.0, shoulder), hand, 1.3)
                .limb(
                    CarvedDark,
                    (hand.0, 20.0, hand.2),
                    (hand.0, 24.0, hand.2 + 1.5),
                    0.7,
                )
                .cube(
                    CarvedLight,
                    (hand.0 - 2.4, hand.0 + 2.4),
                    (22.8, 25.8),
                    (hand.2 - 0.4, hand.2 + 3.4),
                )
                .limb(
                    Carved,
                    (left, 16.0, shoulder),
                    (left + 0.8, 20.5, hip + 1.5),
                    1.3,
                )
                .cube(
                    CarvedDark,
                    (MID - 1.0, MID + 2.6),
                    (22.0, 24.8),
                    (BASE, BASE + 2.4),
                )
                .cube(
                    CarvedLight,
                    (MID - 3.4, MID + 4.6),
                    (21.4, 25.2),
                    (BASE + 2.4, BASE + 4.4),
                );
        }
        Pose::Mourned => {
            // Hands folded on the hilt of a sword that stands on its point.
            let hilt = hip + 3.4;
            k.limb(CarvedLight, (MID, 23.6, BASE), (MID, 23.6, hilt), 0.8)
                .cube(
                    CarvedDark,
                    (MID - 3.0, MID + 3.0),
                    (22.8, 24.4),
                    (hilt - 1.0, hilt),
                )
                .limb(
                    Carved,
                    (left, 16.0, shoulder),
                    (MID - 1.0, 22.6, hilt + 1.2),
                    1.3,
                )
                .limb(
                    Carved,
                    (right, 16.0, shoulder),
                    (MID + 1.0, 22.6, hilt + 1.2),
                    1.3,
                )
                .cube(
                    CarvedDark,
                    (MID - w + 0.4, MID + w - 0.4),
                    (10.5, 12.9),
                    (BASE, neck - 2.6),
                );
        }
        Pose::Leading => {
            let staff = left - 2.4;
            k.limb(
                Carved,
                (left, 16.0, shoulder),
                (staff, 18.5, hip + 4.0),
                1.3,
            )
            .limb(
                CarvedDark,
                (staff, 19.0, BASE + 0.7),
                (staff, 19.0, 29.0),
                0.8,
            )
            .cube(
                CarvedLight,
                (staff - 1.6, staff + 1.6),
                (17.4, 20.6),
                (26.5, 29.5),
            )
            .limb(
                Carved,
                (right, 16.5, shoulder),
                (29.0, 18.5, shoulder + 1.0),
                1.3,
            )
            .cube(
                CarvedDark,
                (MID - w - 1.0, MID + w + 1.0),
                (10.8, 12.9),
                (BASE + 1.0, neck),
            );
        }
    }
}

fn crown(k: &mut Kit, b: &Build, up: f32) {
    let r = b.head * 0.5 + 0.3;
    let up = up.min(27.4);
    k.cube(
        CarvedLight,
        (MID - r, MID + r),
        (15.8 - r, 15.8 + r),
        (up, up + 1.1),
    );
    for x in [MID - r, MID - 0.6, MID + r - 1.2] {
        k.cube(
            CarvedLight,
            (x, x + 1.2),
            (15.8 + r - 1.2, 15.8 + r),
            (up + 1.1, up + 2.6),
        )
        .cube(
            CarvedLight,
            (x, x + 1.2),
            (15.8 - r, 15.8 - r + 1.2),
            (up + 1.1, up + 2.6),
        );
    }
}

/// The head over `neck`, its middle `y` deep, with what tells the folk.
fn head(k: &mut Kit, folk: Folk, b: &Build, neck: f32, y: f32) {
    let r = b.head * 0.5;
    let top = neck + b.head;
    let front = y + r;
    let sides = [-1.0, 1.0];
    let span = |a: f32, b: f32| (a.min(b), a.max(b));
    k.cube(CarvedLight, (MID - r, MID + r), (y - r, front), (neck, top));
    let hair = |k: &mut Kit| {
        k.cube(
            CarvedDark,
            (MID - r - 0.3, MID + r + 0.3),
            (y - r - 0.5, y),
            (neck - 0.6, top),
        )
        .cube(
            CarvedDark,
            (MID - r - 0.3, MID + r + 0.3),
            (y - r - 0.5, front - 1.0),
            (top - 1.0, top + 0.5),
        );
    };
    // The eyes, one dark line.
    let eyes = neck + b.head * 0.52;
    k.cube(
        CarvedDark,
        (MID - r + 0.7, MID + r - 0.7),
        (front, front + 0.25),
        (eyes, eyes + 0.9),
    );
    match folk {
        Folk::Men => hair(k),
        Folk::HalfElf | Folk::Elf => {
            hair(k);
            let tall = if folk == Folk::Elf { 3.4 } else { 1.6 };
            for s in sides {
                let x = MID + s * r;
                k.cube(
                    CarvedLight,
                    span(x, x + s * 1.4),
                    (y - 1.0, y + 0.8),
                    (neck + 1.6, neck + 2.6 + tall),
                );
            }
        }
        Folk::Dwarf => {
            hair(k);
            k.cube(
                CarvedDark,
                (MID - r - 0.6, MID + r + 0.6),
                (front - 1.0, front + 1.8),
                (neck - 1.6, neck + 2.4),
            )
            .cube(
                CarvedDark,
                (MID - r + 0.6, MID + r - 0.6),
                (front - 0.4, front + 1.6),
                (neck - 5.0, neck - 1.6),
            );
        }
        Folk::Orc => {
            k.cube(
                Carved,
                (MID - r - 0.3, MID + r + 0.3),
                (front - 1.0, front + 1.2),
                (neck, neck + 2.0),
            )
            .cube(
                CarvedDark,
                (MID - 0.8, MID + 0.8),
                (y - r - 0.4, front - 0.5),
                (top, top + 1.6),
            );
            for s in sides {
                let x = MID + s * 1.9;
                k.cube(
                    CarvedLight,
                    (x - 0.7, x + 0.7),
                    (front + 1.0, front + 2.0),
                    (neck + 1.2, neck + 3.8),
                );
            }
        }
        Folk::Goblin => {
            for s in sides {
                let x = MID + s * r;
                k.cube(
                    CarvedLight,
                    span(x, x + s * 2.6),
                    (y - 0.8, y + 0.8),
                    (neck + 1.8, neck + 4.2),
                )
                .cube(
                    CarvedLight,
                    span(x + s * 2.6, x + s * 4.6),
                    (y - 0.8, y + 0.8),
                    (neck + 2.8, neck + 4.8),
                );
            }
            k.cube(
                CarvedLight,
                (MID - 0.8, MID + 0.8),
                (front, front + 2.0),
                (neck + 1.2, neck + 2.6),
            );
        }
        Folk::StagWildblood => {
            hair(k);
            for s in sides {
                let x = MID + s * 1.8;
                let tip = MID + s * 5.2;
                k.limb(
                    CarvedDark,
                    (x, y - 0.5, top),
                    (tip, y - 0.5, (top + 4.6).min(29.2)),
                    0.7,
                )
                .limb(
                    CarvedDark,
                    (MID + s * 3.4, y - 0.5, top + 2.0),
                    (MID + s * 3.4, y - 0.5, 29.0),
                    0.6,
                )
                .limb(
                    CarvedDark,
                    (tip, y - 0.5, top + 2.2),
                    (tip + s * 1.6, y - 0.5, top + 2.2),
                    0.6,
                );
            }
        }
        Folk::HareWildblood => {
            for s in sides {
                let x = MID + s * 1.5;
                k.cube(
                    CarvedLight,
                    (x - 1.0, x + 1.0),
                    (y - 1.2, y + 0.2),
                    (top, (top + 6.5).min(30.0)),
                )
                .cube(
                    CarvedDark,
                    (x - 0.4, x + 0.4),
                    (y + 0.2, y + 0.4),
                    (top + 0.6, (top + 5.4).min(29.4)),
                );
            }
            k.cube(
                CarvedLight,
                (MID - 1.2, MID + 1.2),
                (front, front + 1.0),
                (neck + 0.8, neck + 2.2),
            );
        }
        Folk::BoarWildblood => {
            k.cube(
                Carved,
                (MID - 1.9, MID + 1.9),
                (front, front + 2.8),
                (neck + 0.6, neck + 3.2),
            )
            .cube(
                CarvedDark,
                (MID - 0.9, MID + 0.9),
                (y - r - 0.8, front - 1.0),
                (top, top + 1.4),
            );
            for s in sides {
                let x = MID + s * 2.6;
                k.cube(
                    CarvedLight,
                    (x - 0.6, x + 0.6),
                    (front + 1.0, front + 2.2),
                    (neck + 1.4, neck + 4.4),
                )
                .cube(
                    CarvedDark,
                    span(MID + s * (r - 1.0), MID + s * (r + 1.0)),
                    (y - 1.0, y + 0.6),
                    (top - 0.6, top + 1.4),
                );
            }
        }
    }
}

fn beast(k: &mut Kit, kind: BeastKind) {
    let sides = [-1.0, 1.0];
    let span = |a: f32, b: f32| -> Span { (a.min(b), a.max(b)) };
    match kind {
        BeastKind::Wyrm => {
            // A coiled body, the neck up out of it, small wings.
            k.drum(Carved, (16.0, 15.5), 8.6, (BASE, BASE + 3.4))
                .drum(CarvedDark, (16.0, 15.0), 6.6, (BASE + 3.4, BASE + 4.2))
                .drum(Carved, (15.5, 14.6), 6.2, (BASE + 4.2, BASE + 7.2))
                .limb(
                    Carved,
                    (21.0, 20.0, BASE + 1.0),
                    (26.0, 23.0, BASE + 1.0),
                    1.1,
                )
                .limb(
                    Carved,
                    (16.0, 13.0, BASE + 7.0),
                    (17.5, 15.0, BASE + 14.0),
                    2.0,
                )
                .limb(
                    Carved,
                    (17.5, 15.0, BASE + 14.0),
                    (16.0, 19.0, BASE + 18.0),
                    1.8,
                )
                .cube(
                    CarvedLight,
                    (13.2, 18.8),
                    (18.0, 22.0),
                    (BASE + 16.5, BASE + 21.0),
                )
                .cube(
                    CarvedLight,
                    (14.0, 18.0),
                    (22.0, 26.5),
                    (BASE + 18.0, BASE + 20.2),
                )
                .cube(
                    Carved,
                    (14.4, 17.6),
                    (22.0, 25.5),
                    (BASE + 15.6, BASE + 17.0),
                )
                .cube(
                    CarvedDark,
                    (14.0, 15.2),
                    (21.8, 22.4),
                    (BASE + 19.0, BASE + 20.2),
                )
                .cube(
                    CarvedDark,
                    (16.8, 18.0),
                    (21.8, 22.4),
                    (BASE + 19.0, BASE + 20.2),
                );
            for s in sides {
                let x = MID + s * 2.2;
                k.limb(
                    CarvedDark,
                    (x, 18.0, BASE + 21.0),
                    (x + s, 15.5, BASE + 23.0),
                    0.7,
                );
                wing(k, s, (11.5, 13.0), BASE + 8.0, 9.5, 8.5);
            }
        }
        BeastKind::Giant => {
            // Broad and hunched with a club, a tower no higher than its knee.
            for (x, y) in [(9.0, 12.0), (17.5, 14.0)] {
                k.cube(Carved, (x, x + 5.5), (y, y + 5.0), (BASE, BASE + 7.0))
                    .cube(
                        CarvedDark,
                        (x - 0.5, x + 6.0),
                        (y, y + 6.5),
                        (BASE, BASE + 1.8),
                    );
            }
            k.cube(
                CarvedDark,
                (8.5, 23.5),
                (11.5, 19.0),
                (BASE + 6.0, BASE + 9.0),
            )
            .cube(Carved, (8.0, 24.0), (11.0, 19.0), (BASE + 9.0, BASE + 17.5))
            .cube(
                CarvedLight,
                (6.5, 25.5),
                (11.5, 18.5),
                (BASE + 14.5, BASE + 18.0),
            )
            .cube(
                CarvedLight,
                (13.2, 18.8),
                (14.5, 20.0),
                (BASE + 17.5, BASE + 23.0),
            )
            .cube(
                CarvedDark,
                (13.0, 19.0),
                (14.3, 17.0),
                (BASE + 20.0, BASE + 23.6),
            )
            .cube(
                CarvedDark,
                (13.6, 18.4),
                (20.0, 20.8),
                (BASE + 17.0, BASE + 19.4),
            )
            .limb(
                Carved,
                (6.5, 15.0, BASE + 15.0),
                (6.0, 19.0, BASE + 6.5),
                1.9,
            )
            .limb(
                Carved,
                (25.5, 15.0, BASE + 15.5),
                (27.5, 18.0, BASE + 11.0),
                1.9,
            )
            .limb(
                CarvedDark,
                (27.5, 18.5, BASE + 10.0),
                (27.5, 17.0, BASE + 17.0),
                1.1,
            )
            .cube(CarvedDark, (25.0, 30.0), (14.5, 19.5), (BASE + 17.0, 30.0))
            .cube(CarvedLight, (11.8, 15.8), (21.0, 25.0), (BASE, BASE + 4.6))
            .cube(
                CarvedDark,
                (11.2, 16.4),
                (20.4, 25.6),
                (BASE + 4.6, BASE + 5.8),
            );
        }
        BeastKind::Roc => {
            k.cube(
                Carved,
                (12.5, 19.5),
                (11.5, 20.0),
                (BASE + 5.0, BASE + 14.0),
            )
            .cube(
                CarvedLight,
                (13.0, 19.0),
                (18.0, 21.0),
                (BASE + 8.0, BASE + 14.5),
            )
            .cube(
                CarvedLight,
                (13.5, 18.5),
                (16.0, 21.5),
                (BASE + 14.5, BASE + 19.5),
            )
            .cube(
                CarvedDark,
                (14.8, 17.2),
                (21.5, 25.0),
                (BASE + 15.6, BASE + 17.6),
            )
            .cube(
                CarvedDark,
                (15.0, 17.0),
                (23.6, 25.0),
                (BASE + 14.4, BASE + 15.6),
            )
            .cube(
                CarvedDark,
                (13.8, 14.9),
                (21.3, 21.8),
                (BASE + 17.4, BASE + 18.5),
            )
            .cube(
                CarvedDark,
                (17.1, 18.2),
                (21.3, 21.8),
                (BASE + 17.4, BASE + 18.5),
            )
            .cube(
                CarvedDark,
                (13.0, 19.0),
                (7.5, 11.5),
                (BASE + 3.0, BASE + 6.0),
            );
            for s in sides {
                let x = MID + s * 2.2;
                k.cube(
                    CarvedDark,
                    (x - 0.8, x + 0.8),
                    (15.0, 16.6),
                    (BASE, BASE + 5.0),
                )
                .cube(
                    CarvedDark,
                    (x - 1.6, x + 1.6),
                    (15.0, 20.0),
                    (BASE, BASE + 1.2),
                );
                wing(k, s, (3.5, 15.5), BASE + 12.0, 14.0, 12.0);
            }
        }
        BeastKind::Hydra => {
            k.drum(Carved, (16.0, 14.5), 7.6, (BASE + 1.5, BASE + 8.0))
                .drum(CarvedDark, (16.0, 14.5), 5.6, (BASE + 8.0, BASE + 9.0));
            for (x, y) in [(8.5, 9.0), (20.5, 9.0), (8.5, 18.0), (20.5, 18.0)] {
                k.cube(CarvedDark, (x, x + 3.5), (y, y + 4.0), (BASE, BASE + 3.5));
            }
            for (at, mid, top) in [
                (11.5, 6.5, (4.5, 19.5, 13.5)),
                (14.0, 11.0, (10.5, 21.0, 19.5)),
                (17.5, 20.5, (21.5, 20.5, 21.0)),
                (20.5, 26.0, (27.5, 19.5, 14.5)),
            ] {
                let bend = (mid, 15.5, BASE + top.2 - 4.5);
                let end = (top.0, top.1 - 2.0, BASE + top.2);
                k.limb(Carved, (at, 14.5, BASE + 8.0), bend, 1.3)
                    .limb(Carved, bend, end, 1.2)
                    .cube(
                        CarvedLight,
                        (top.0 - 1.9, top.0 + 1.9),
                        (top.1 - 2.4, top.1 + 3.6),
                        (BASE + top.2 - 0.6, BASE + top.2 + 2.6),
                    )
                    .cube(
                        CarvedDark,
                        (top.0 - 1.9, top.0 + 1.9),
                        (top.1 + 3.6, top.1 + 3.9),
                        (BASE + top.2 + 0.2, BASE + top.2 + 1.0),
                    );
            }
        }
        BeastKind::Titan => {
            // A hill on legs: rocky shoulders, a low head, fists on the ground.
            for s in sides {
                let leg = span(MID + s * 1.0, MID + s * 5.6);
                k.cube(Carved, leg, (11.0, 17.0), (BASE, BASE + 7.0))
                    .cube(
                        Carved,
                        span(MID + s * 8.6, MID + s * 13.0),
                        (13.5, 18.5),
                        (BASE + 5.0, BASE + 15.0),
                    )
                    .cube(
                        CarvedDark,
                        span(MID + s * 8.0, MID + s * 14.0),
                        (13.5, 20.5),
                        (BASE, BASE + 5.0),
                    )
                    .cube(
                        CarvedLight,
                        span(MID + s * 5.0, MID + s * 14.0),
                        (10.0, 19.0),
                        (BASE + 15.0, BASE + 19.5),
                    )
                    .cube(
                        CarvedDark,
                        span(MID + s * 7.0, MID + s * 11.5),
                        (11.0, 16.0),
                        (BASE + 19.5, BASE + 22.5),
                    )
                    .cube(
                        CarvedDark,
                        span(MID + s * 0.8, MID + s * 2.2),
                        (21.5, 21.9),
                        (BASE + 16.6, BASE + 18.0),
                    );
            }
            k.cube(Carved, (9.5, 22.5), (11.0, 18.0), (BASE + 7.0, BASE + 11.0))
                .cube(
                    Carved,
                    (8.0, 24.0),
                    (10.0, 19.0),
                    (BASE + 11.0, BASE + 17.0),
                )
                .cube(
                    CarvedDark,
                    (15.4, 16.6),
                    (19.0, 19.5),
                    (BASE + 8.0, BASE + 13.5),
                )
                .cube(
                    CarvedLight,
                    (12.6, 19.4),
                    (15.0, 21.5),
                    (BASE + 14.5, BASE + 20.5),
                );
        }
        BeastKind::Demon => {
            for s in sides {
                let x = MID + s * 2.6;
                k.cube(Carved, (x - 1.5, x + 1.5), (13.5, 17.5), (BASE, BASE + 7.0))
                    .cube(
                        CarvedDark,
                        (x - 1.9, x + 1.9),
                        (13.5, 19.5),
                        (BASE, BASE + 1.6),
                    )
                    .limb(
                        CarvedDark,
                        (MID + s * 2.0, 16.0, BASE + 19.0),
                        (MID + s * 5.2, 16.0, BASE + 21.0),
                        0.9,
                    )
                    .limb(
                        CarvedDark,
                        (MID + s * 5.2, 16.0, BASE + 21.0),
                        (MID + s * 5.6, 16.0, 29.5),
                        0.8,
                    )
                    .limb(
                        Carved,
                        (MID + s * 5.4, 16.0, BASE + 13.0),
                        (MID + s * 7.0, 21.0, BASE + 10.0),
                        1.3,
                    )
                    .cube(
                        CarvedLight,
                        span(MID + s * 5.6, MID + s * 8.4),
                        (21.0, 23.6),
                        (BASE + 8.6, BASE + 11.6),
                    );
                wing(k, s, (9.0, 12.0), BASE + 13.0, 12.5, 11.0);
            }
            k.cube(
                Carved,
                (11.5, 20.5),
                (12.5, 18.5),
                (BASE + 7.0, BASE + 14.5),
            )
            .cube(
                CarvedDark,
                (13.0, 19.0),
                (18.5, 19.0),
                (BASE + 7.5, BASE + 11.0),
            )
            .cube(
                CarvedLight,
                (13.4, 18.6),
                (13.5, 19.0),
                (BASE + 14.5, BASE + 19.5),
            )
            .cube(
                CarvedDark,
                (14.0, 18.0),
                (19.0, 19.3),
                (BASE + 17.0, BASE + 18.0),
            )
            .limb(
                CarvedDark,
                (16.0, 12.0, BASE + 5.0),
                (21.0, 9.0, BASE + 1.0),
                0.9,
            );
        }
    }
}

/// A wing spread to side `s`, its root `y` deep with its top at `z`, `out`
/// long and rising `up` toward the tip.
fn wing(k: &mut Kit, s: f32, y: Span, z: f32, out: f32, up: f32) {
    const FEATHERS: i32 = 5;
    let step = out / FEATHERS as f32;
    for i in 0..FEATHERS {
        let t = i as f32 / (FEATHERS - 1) as f32;
        let near = MID + s * (2.0 + step * i as f32);
        let far = near + s * step;
        let x = (near.min(far).max(0.5), near.max(far).min(31.5));
        let top = (z + up * (t * 1.6).min(1.0)).min(29.8);
        let hang = top - 9.0 + 4.0 * t;
        let back = y.0 + (y.1 - y.0) * 0.45;
        k.cube(Carved, x, (back, back + 1.6), (hang.max(BASE), top - 1.4))
            .cube(CarvedDark, x, (back - 0.3, back + 2.2), (top - 1.4, top));
    }
}
