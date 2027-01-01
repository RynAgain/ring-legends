//! What a person looks like: hair, beard, eyes, skin, build, height, face,
//! marks and the clothes they favour (see 12, How a person looks).
//!
//! Nothing here is stored. Like [`Mind`], it is worked out from the world
//! seed, the person and their parents, so the same person always looks the
//! same. The page that describes a person and every drawing of them read
//! this one answer, and the strong, tough or commanding body comes from the
//! same values as [`Mind::words`].

use crate::{Attribute, Folk, LifeStage, Mind, PersonId, Register, Rng, Sex};

const LOOKS_SALT: u64 = 0x9d1c_6f2e_71b5_43a7;
/// How many parents up a feature is followed before the ancestor reached
/// keeps their own.
const MOST_UP: usize = 64;

/// A feature that runs in the family. The number keeps each one's rolls
/// apart.
#[derive(Clone, Copy)]
enum Trait {
    Hair = 1,
    Eyes,
    Skin,
    Girth,
    Height,
    Face,
    Nose,
    Mark,
    Bald,
    Cloth,
}

/// The chosen things, rolled for the person alone.
const OWN_STYLE: u64 = 21;
const OWN_BEARD: u64 = 22;
const OWN_GREY: u64 = 23;
const OWN_CLOTH: u64 = 24;
const OWN_MARK: u64 = 25;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Hair {
    Black,
    DarkBrown,
    #[default]
    Brown,
    Auburn,
    Red,
    Copper,
    Sandy,
    Golden,
    Silver,
    Ash,
}

impl Hair {
    pub const ALL: [Hair; 10] = [
        Hair::Black,
        Hair::DarkBrown,
        Hair::Brown,
        Hair::Auburn,
        Hair::Red,
        Hair::Copper,
        Hair::Sandy,
        Hair::Golden,
        Hair::Silver,
        Hair::Ash,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Hair::Black => "black",
            Hair::DarkBrown => "dark brown",
            Hair::Brown => "brown",
            Hair::Auburn => "auburn",
            Hair::Red => "red",
            Hair::Copper => "copper",
            Hair::Sandy => "sandy",
            Hair::Golden => "golden",
            Hair::Silver => "silver-fair",
            Hair::Ash => "ash-brown",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HairStyle {
    Bald,
    Cropped,
    #[default]
    Short,
    Tousled,
    Long,
    Tail,
    Bun,
    Braid,
    TwoBraids,
    /// On a shaved head, as orcs wear it.
    Topknot,
    Crest,
    /// The little that grows on a goblin.
    Tuft,
    Bunches,
}

impl HairStyle {
    pub const ALL: [HairStyle; 13] = [
        HairStyle::Bald,
        HairStyle::Cropped,
        HairStyle::Short,
        HairStyle::Tousled,
        HairStyle::Long,
        HairStyle::Tail,
        HairStyle::Bun,
        HairStyle::Braid,
        HairStyle::TwoBraids,
        HairStyle::Topknot,
        HairStyle::Crest,
        HairStyle::Tuft,
        HairStyle::Bunches,
    ];

    /// The words for hair of `colour`, as "red hair in one thick braid".
    pub fn words(self, colour: &str) -> String {
        let a = match colour.as_bytes() {
            [b'a' | b'e' | b'i' | b'o' | b'u', ..] => "an",
            _ => "a",
        };
        match self {
            HairStyle::Bald => "a bald head".to_string(),
            HairStyle::Cropped => format!("{colour} hair cropped close"),
            HairStyle::Short => format!("short {colour} hair"),
            HairStyle::Tousled => format!("tousled {colour} hair"),
            HairStyle::Long => format!("long loose {colour} hair"),
            HairStyle::Tail => format!("{colour} hair tied back in a tail"),
            HairStyle::Bun => format!("{colour} hair pinned up in a bun"),
            HairStyle::Braid => format!("{colour} hair in one thick braid"),
            HairStyle::TwoBraids => format!("{colour} hair in two braids"),
            HairStyle::Topknot => format!("a shaved head with {a} {colour} topknot"),
            HairStyle::Crest => format!("a shaved head with {a} {colour} crest"),
            HairStyle::Tuft => format!("a single tuft of {colour} hair"),
            HairStyle::Bunches => format!("{colour} hair in two bunches"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Beard {
    #[default]
    None,
    Moustache,
    /// A tuft on the chin.
    Chin,
    Short,
    Full,
    Long,
    Forked,
    Braided,
    /// The long side locks dwarf women grow.
    Locks,
}

impl Beard {
    pub const ALL: [Beard; 9] = [
        Beard::None,
        Beard::Moustache,
        Beard::Chin,
        Beard::Short,
        Beard::Full,
        Beard::Long,
        Beard::Forked,
        Beard::Braided,
        Beard::Locks,
    ];

    /// None for a bare chin.
    pub fn words(self) -> Option<&'static str> {
        Some(match self {
            Beard::None => return None,
            Beard::Moustache => "a heavy moustache",
            Beard::Chin => "a tuft of beard on the chin",
            Beard::Short => "a short beard",
            Beard::Full => "a full beard",
            Beard::Long => "a beard down to the belt",
            Beard::Forked => "a beard combed into a fork",
            Beard::Braided => "a beard plaited and banded",
            Beard::Locks => "a beard worn as two long side locks",
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Eyes {
    #[default]
    Brown,
    Hazel,
    Green,
    Blue,
    Grey,
    Amber,
    Red,
}

impl Eyes {
    pub const ALL: [Eyes; 7] = [
        Eyes::Brown,
        Eyes::Hazel,
        Eyes::Green,
        Eyes::Blue,
        Eyes::Grey,
        Eyes::Amber,
        Eyes::Red,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Eyes::Brown => "brown",
            Eyes::Hazel => "hazel",
            Eyes::Green => "green",
            Eyes::Blue => "blue",
            Eyes::Grey => "grey",
            Eyes::Amber => "amber",
            Eyes::Red => "red",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Face {
    #[default]
    Round,
    Square,
    Long,
}

impl Face {
    pub const ALL: [Face; 3] = [Face::Round, Face::Square, Face::Long];

    pub fn word(self) -> &'static str {
        match self {
            Face::Round => "round",
            Face::Square => "square",
            Face::Long => "long",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Nose {
    #[default]
    Small,
    Broad,
    Long,
}

impl Nose {
    pub const ALL: [Nose; 3] = [Nose::Small, Nose::Broad, Nose::Long];

    pub fn word(self) -> &'static str {
        match self {
            Nose::Small => "small",
            Nose::Broad => "broad",
            Nose::Long => "long",
        }
    }
}

/// Something on the face that tells them from their kin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaceMark {
    Freckles,
    Mole,
    Birthmark,
    GapTooth,
    HeavyBrows,
}

impl FaceMark {
    pub const ALL: [FaceMark; 5] = [
        FaceMark::Freckles,
        FaceMark::Mole,
        FaceMark::Birthmark,
        FaceMark::GapTooth,
        FaceMark::HeavyBrows,
    ];

    pub fn words(self) -> &'static str {
        match self {
            FaceMark::Freckles => "freckles across the nose",
            FaceMark::Mole => "a mole on one cheek",
            FaceMark::Birthmark => "a dark birthmark beside one eye",
            FaceMark::GapTooth => "a gap between the front teeth",
            FaceMark::HeavyBrows => "heavy brows",
        }
    }
}

/// What they wear about their work when not in armour.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Dress {
    #[default]
    Tunic,
    Apron,
    Coat,
}

impl Dress {
    pub const ALL: [Dress; 3] = [Dress::Tunic, Dress::Apron, Dress::Coat];
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Dye {
    #[default]
    Blue,
    Green,
    Red,
    Ochre,
    Purple,
    Teal,
    Grey,
    Brown,
}

impl Dye {
    pub const ALL: [Dye; 8] = [
        Dye::Blue,
        Dye::Green,
        Dye::Red,
        Dye::Ochre,
        Dye::Purple,
        Dye::Teal,
        Dye::Grey,
        Dye::Brown,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Dye::Blue => "blue",
            Dye::Green => "green",
            Dye::Red => "red",
            Dye::Ochre => "ochre",
            Dye::Purple => "purple",
            Dye::Teal => "teal",
            Dye::Grey => "grey",
            Dye::Brown => "brown",
        }
    }
}

/// Everything about a person that shows, but for wounds and arms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Looks {
    /// The colour they were born with; see `grey`.
    pub hair: Hair,
    /// 0 not grey, 1 greying, 2 grey, 3 white.
    pub grey: u8,
    pub style: HairStyle,
    pub beard: Beard,
    pub eyes: Eyes,
    /// From 0, the palest of their folk, to 4, the darkest.
    pub skin: u8,
    /// Lean, middling or stout: -1, 0 or 1. So too the next four.
    pub girth: i8,
    pub height: i8,
    /// Weak or strong, frail or tough, easy to overlook or commanding, as
    /// [`Mind::words`] says.
    pub strength: i8,
    pub toughness: i8,
    pub presence: i8,
    pub face: Face,
    pub nose: Nose,
    pub marks: [Option<FaceMark>; 2],
    /// Ears given for children (see 13).
    pub ears_lost: u8,
    pub dress: Dress,
    pub cloth: Dye,
    /// The colour of their family's collars and belts.
    pub trim: Dye,
}

fn roll(seed: u64, person: PersonId, what: u64) -> Rng {
    Rng::mixed(
        seed ^ u64::from(person).rotate_left(31)
            ^ what.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ LOOKS_SALT,
    )
}

/// One of `from`, each as likely as its weight.
fn weighted<T: Copy>(rng: &mut Rng, from: &[(T, i32)]) -> T {
    let all = from.iter().map(|f| f.1).sum();
    let mut at = rng.range_i32(0, all);
    for &(what, weight) in from {
        at -= weight;
        if at < 0 {
            return what;
        }
    }
    from[0].0
}

fn hairs(folk: Folk) -> &'static [(Hair, i32)] {
    use Hair::*;
    match folk {
        Folk::Men => &[
            (Black, 2),
            (DarkBrown, 4),
            (Brown, 5),
            (Auburn, 2),
            (Red, 1),
            (Sandy, 3),
            (Golden, 2),
        ],
        Folk::Dwarf => &[
            (Red, 5),
            (Copper, 4),
            (Auburn, 3),
            (Black, 2),
            (Brown, 2),
            (Sandy, 1),
        ],
        Folk::Elf => &[
            (Golden, 5),
            (Silver, 4),
            (Sandy, 2),
            (Black, 2),
            (Copper, 1),
        ],
        Folk::HalfElf => &[(Brown, 3), (Sandy, 3), (Golden, 3), (Auburn, 2), (Black, 1)],
        Folk::Orc | Folk::Goblin => &[(Black, 6), (DarkBrown, 2), (Ash, 2), (Auburn, 1)],
        Folk::StagWildblood => &[(DarkBrown, 3), (Brown, 4), (Auburn, 3), (Copper, 1)],
        Folk::HareWildblood => &[(Ash, 5), (Sandy, 3), (Silver, 1), (Brown, 2)],
        Folk::BoarWildblood => &[(Black, 3), (DarkBrown, 5), (Ash, 2), (Auburn, 1)],
    }
}

fn eyes(folk: Folk) -> &'static [(Eyes, i32)] {
    use Eyes::*;
    match folk {
        Folk::Elf | Folk::HalfElf => &[(Green, 4), (Grey, 3), (Blue, 3), (Hazel, 1), (Amber, 1)],
        Folk::Orc | Folk::Goblin => &[(Amber, 4), (Red, 3), (Brown, 2), (Green, 1)],
        Folk::StagWildblood | Folk::HareWildblood | Folk::BoarWildblood => {
            &[(Brown, 5), (Amber, 3), (Hazel, 2)]
        }
        _ => &[(Brown, 5), (Hazel, 2), (Blue, 3), (Grey, 2), (Green, 1)],
    }
}

fn style(folk: Folk, sex: Sex, stage: LifeStage, rng: &mut Rng) -> HairStyle {
    use HairStyle::*;
    let from: &[(HairStyle, i32)] = match (folk, sex, stage >= LifeStage::Adult) {
        (Folk::Orc, Sex::Male, _) => &[(Topknot, 4), (Crest, 3), (Bald, 2), (Tail, 1)],
        (Folk::Orc, Sex::Female, _) => &[(Topknot, 3), (Braid, 3), (Crest, 2), (Tail, 2)],
        (Folk::Goblin, Sex::Male, _) => &[(Tuft, 4), (Crest, 3), (Bald, 2)],
        (Folk::Goblin, Sex::Female, _) => &[(Bunches, 4), (Tail, 2), (Crest, 1), (Tuft, 1)],
        (_, Sex::Male, false) => &[(Short, 4), (Tousled, 4), (Cropped, 1)],
        (_, Sex::Female, false) => &[(Bunches, 3), (Braid, 2), (TwoBraids, 2), (Long, 2)],
        (Folk::Elf, Sex::Male, true) => &[(Long, 5), (Tail, 3), (Short, 2), (Braid, 1)],
        (_, Sex::Male, true) => &[(Short, 5), (Tousled, 3), (Cropped, 3), (Tail, 2), (Long, 2)],
        (_, Sex::Female, true) => &[
            (Braid, 4),
            (Long, 4),
            (Bun, 3),
            (Tail, 3),
            (TwoBraids, 2),
            (Short, 1),
        ],
    };
    weighted(rng, from)
}

fn beard(folk: Folk, sex: Sex, rng: &mut Rng) -> Beard {
    use Beard::*;
    let from: &[(Beard, i32)] = match (folk, sex) {
        (Folk::Dwarf, Sex::Female) => return Locks,
        (_, Sex::Female) | (Folk::Elf | Folk::HareWildblood, _) => return None,
        (Folk::Dwarf, _) => &[(Full, 4), (Long, 4), (Forked, 2), (Braided, 3)],
        (Folk::HalfElf, _) => &[(None, 6), (Short, 1), (Chin, 1)],
        (Folk::Orc | Folk::Goblin, _) => &[(None, 4), (Chin, 2)],
        (Folk::StagWildblood, _) => &[(None, 2), (Chin, 2), (Short, 2), (Full, 1)],
        _ => &[
            (None, 5),
            (Moustache, 2),
            (Chin, 1),
            (Short, 4),
            (Full, 3),
            (Long, 1),
        ],
    };
    weighted(rng, from)
}

impl Looks {
    /// How `id` looks now.
    pub fn of(people: &Register, id: PersonId) -> Looks {
        let seed = people.seed;
        let p = people.get(id);
        let age = p.age(people.year);
        let stage = p.stage(people.year);
        let old = p.folk.old_age();
        // Percent of old age.
        let worn = if p.demon { 0 } else { age * 100 / old.max(1) };

        // The ancestor `what` comes from, and their roll for it.
        let from = |what: Trait| {
            let mut who = id;
            for _ in 0..MOST_UP {
                let mut rng = roll(seed, who, what as u64);
                let p = people.get(who);
                let strays = !matches!(what, Trait::Eyes | Trait::Skin) && rng.chance(0.15);
                let parents = match (p.mother, p.father) {
                    (Some(m), Some(f)) => Some(if rng.chance(0.5) { m } else { f }),
                    (one, other) => one.or(other),
                };
                match parents {
                    Some(up) if !strays => who = up,
                    _ => break,
                }
            }
            // Apart from the rolls that led here.
            (people.get(who).folk, roll(seed, who, what as u64 + 100))
        };
        let pick = |what: Trait| from(what).1;
        let step = |what: Trait| weighted(&mut pick(what), &[(-1, 3), (0, 4), (1, 3)]);

        let hair = {
            let (folk, mut rng) = from(Trait::Hair);
            weighted(&mut rng, hairs(folk))
        };
        let eyes = {
            let (folk, mut rng) = from(Trait::Eyes);
            weighted(&mut rng, eyes(folk))
        };
        let grown = stage >= LifeStage::Adult;
        let greys_at = 65 + roll(seed, id, OWN_GREY).range_i32(0, 26);
        let grey = match worn - greys_at {
            i32::MIN..0 => 0,
            0..10 => 1,
            10..35 => 2,
            _ => 3,
        };
        let balds = p.sex == Sex::Male
            && !matches!(p.folk, Folk::Elf | Folk::HareWildblood)
            && worn >= 60
            && pick(Trait::Bald).chance(0.35);
        let style = if balds {
            HairStyle::Bald
        } else {
            style(p.folk, p.sex, stage, &mut roll(seed, id, OWN_STYLE))
        };
        let family_mark = {
            let mut rng = pick(Trait::Mark);
            weighted(
                &mut rng,
                &[
                    (None, 5),
                    (Some(FaceMark::Freckles), 2),
                    (Some(FaceMark::HeavyBrows), 2),
                    (Some(FaceMark::GapTooth), 1),
                ],
            )
        };
        let own_mark = weighted(
            &mut roll(seed, id, OWN_MARK),
            &[
                (None, 7),
                (Some(FaceMark::Mole), 2),
                (Some(FaceMark::Birthmark), 1),
            ],
        );
        let mind = Mind::of(people, id);
        let mut own_cloth = roll(seed, id, OWN_CLOTH);
        // Those who live together dress alike: children wear what the
        // parent they follow in this wears.
        let trim = pick(Trait::Cloth).range_i32(0, Dye::ALL.len() as i32) as usize;
        let cloth = own_cloth.range_i32(0, Dye::ALL.len() as i32) as usize;
        Looks {
            hair,
            grey,
            style,
            beard: if grown {
                beard(p.folk, p.sex, &mut roll(seed, id, OWN_BEARD))
            } else {
                Beard::None
            },
            eyes,
            skin: pick(Trait::Skin).range_i32(0, 5) as u8,
            girth: step(Trait::Girth),
            height: step(Trait::Height),
            strength: mind.stands_out(Attribute::Strength),
            toughness: mind.stands_out(Attribute::Toughness),
            presence: mind.stands_out(Attribute::Presence),
            face: weighted(
                &mut pick(Trait::Face),
                &[(Face::Round, 4), (Face::Square, 3), (Face::Long, 3)],
            ),
            nose: weighted(
                &mut pick(Trait::Nose),
                &[(Nose::Small, 4), (Nose::Broad, 3), (Nose::Long, 3)],
            ),
            marks: [family_mark, own_mark],
            ears_lost: if p.folk == Folk::Elf && p.sex == Sex::Male {
                people.ears_given(id)
            } else {
                0
            },
            dress: Dress::ALL[id as usize % Dress::ALL.len()],
            cloth: Dye::ALL[cloth],
            trim: Dye::ALL[trim],
        }
    }

    /// The hair's colour as it is now, greying counted in.
    pub fn hair_word(&self) -> String {
        match self.grey {
            0 => self.hair.word().to_string(),
            1 => format!("greying {}", self.hair.word()),
            2 => "grey".to_string(),
            _ => "white".to_string(),
        }
    }

    /// The skin in words, by what runs in `folk`.
    pub fn skin_word(&self, folk: Folk) -> &'static str {
        let words = match folk {
            Folk::Orc => [
                "pale green",
                "grey-green",
                "moss-green",
                "dark green",
                "slate-green",
            ],
            Folk::Goblin => [
                "yellow",
                "yellow-green",
                "sallow green",
                "olive",
                "mud-green",
            ],
            Folk::StagWildblood => ["pale tan", "tan", "fawn", "brown", "dark brown"],
            Folk::HareWildblood => ["white", "cream", "buff", "grey-brown", "dark grey"],
            Folk::BoarWildblood => ["pale grey", "grey", "grey-brown", "brown", "dark brown"],
            _ => ["pale", "fair", "ruddy", "brown", "dark brown"],
        };
        words[usize::from(self.skin.min(4))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> Register {
        Register::lineage(7, 12)
    }

    #[test]
    fn a_person_always_looks_the_same() {
        let (a, b) = (world(), world());
        for id in 0..a.len() as PersonId {
            assert_eq!(Looks::of(&a, id), Looks::of(&b, id));
        }
    }

    #[test]
    fn a_child_takes_after_its_parents() {
        let people = world();
        let (mut children, mut hair, mut alike) = (0, 0, 0);
        for id in 0..people.len() as PersonId {
            let p = people.get(id);
            let (Some(m), Some(f)) = (p.mother, p.father) else {
                continue;
            };
            let (me, mum, dad) = (
                Looks::of(&people, id),
                Looks::of(&people, m),
                Looks::of(&people, f),
            );
            assert!(
                me.eyes == mum.eyes || me.eyes == dad.eyes,
                "{id} has neither parent's eyes"
            );
            children += 1;
            hair += usize::from(me.hair == mum.hair || me.hair == dad.hair);
            let same = |a: &Looks, b: &Looks| {
                usize::from(a.skin == b.skin)
                    + usize::from(a.face == b.face)
                    + usize::from(a.nose == b.nose)
                    + usize::from(a.height == b.height)
                    + usize::from(a.girth == b.girth)
            };
            alike += usize::from(same(&me, &mum) + same(&me, &dad) >= 4);
        }
        assert!(children > 500, "{children}");
        assert!(hair * 100 > children * 85, "{hair} of {children}");
        assert!(alike * 100 > children * 80, "{alike} of {children}");
    }

    #[test]
    fn the_body_is_what_the_words_say() {
        let people = world();
        let mut seen = [0; 6];
        for id in 0..people.len() as PersonId {
            let l = Looks::of(&people, id);
            let words = Mind::of(&people, id).words();
            let has = |w: &str| words.lines().next().unwrap().split(", ").any(|x| x == w);
            for (i, (value, low, high)) in [
                (l.strength, "weak", "strong"),
                (l.toughness, "frail", "tough"),
                (l.presence, "easy to overlook", "commanding"),
            ]
            .into_iter()
            .enumerate()
            {
                assert_eq!(value < 0, has(low), "{id}: {words}");
                assert_eq!(value > 0, has(high), "{id}: {words}");
                seen[i * 2] += usize::from(value < 0);
                seen[i * 2 + 1] += usize::from(value > 0);
            }
        }
        assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
    }

    #[test]
    fn hair_goes_grey_with_age_and_never_back() {
        let mut people = world();
        let id = (0..people.len() as PersonId)
            .find(|&id| people.get(id).folk == Folk::Men && !people.get(id).demon)
            .unwrap();
        let born = people.get(id).born;
        let mut last = 0;
        for age in 20..100 {
            people.year = born + age;
            let grey = Looks::of(&people, id).grey;
            assert!(grey >= last, "at {age}");
            if age < 35 {
                assert_eq!(grey, 0, "at {age}");
            }
            if people.get(id).stage(people.year) == LifeStage::Elder {
                assert!(grey > 0, "an elder at {age}");
            }
            last = grey;
        }
        assert_eq!(last, 3);
    }

    #[test]
    fn beards_grow_on_those_who_have_them() {
        let people = world();
        for id in 0..people.len() as PersonId {
            let p = people.get(id);
            let beard = Looks::of(&people, id).beard;
            let grown = p.stage(people.year) >= LifeStage::Adult;
            match (p.folk, p.sex) {
                _ if !grown => assert_eq!(beard, Beard::None),
                (Folk::Dwarf, Sex::Female) => assert_eq!(beard, Beard::Locks),
                (Folk::Dwarf, Sex::Male) => assert_ne!(beard, Beard::None),
                (Folk::Elf, _) | (_, Sex::Female) => assert_eq!(beard, Beard::None),
                _ => {}
            }
        }
    }

    #[test]
    fn an_ear_given_is_gone() {
        let mut people =
            Register::seeded_lineage(7, &[(Folk::Elf, crate::Allegiance::Independent)]);
        let father = (0..people.len() as PersonId)
            .find(|&id| {
                let p = people.get(id);
                p.folk == Folk::Elf && p.sex == Sex::Male && people.ears_given(id) == 0
            })
            .unwrap();
        assert_eq!(Looks::of(&people, father).ears_lost, 0);
        people.ear_child(father, &mut Rng::new(1));
        assert_eq!(Looks::of(&people, father).ears_lost, 1);
    }
}
