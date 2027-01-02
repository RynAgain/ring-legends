//! What a great monster is made of and how it is built (see 10). Nothing
//! is stored: the stuff and the anatomy come from the world's seed and the
//! beast's lore index (or, for a forgotten beast or a demon, its name), so
//! one beast is always the same and two of one kind differ.

use super::monster::MonsterAttack;
use crate::{BeastKind, MaterialId, Rng, material};

const FORM_SALT: u64 = 0x5bd1_e995_a7c3_19d7;

/// What a beast's body is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Stuff {
    Flesh,
    Scale,
    Feather,
    Bone,
    Iron,
    Gold,
    Obsidian,
    Ice,
    Salt,
    Mist,
    Smoke,
    Fire,
    Shadow,
    Blood,
}

/// What a stuff does in a fight. Percentages are of the plain figure.
pub struct StuffDef {
    pub name: &'static str,
    /// What the body surface is called.
    pub hide: &'static str,
    /// Mythical stuffs set the cover themselves; living ones add to the
    /// beast's own.
    pub mythical: bool,
    pub cover: i32,
    /// Harm that kills it.
    pub hp: i32,
    /// Damage taken from cutting and from battering blows.
    pub edge: i32,
    pub blunt: i32,
    /// Strength of its blows.
    pub power: i32,
    /// Strength of its fire breath.
    pub fire: i32,
    /// A special attack that comes with the stuff.
    pub attack: Option<MonsterAttack>,
    /// The log's words when a blow does nothing.
    pub turned: &'static str,
    /// How the stuff shows in the threat line.
    pub weakness: &'static str,
}

/// Saves keep a demon's ash by its place in this list: new ones go last.
const MYTHICAL: [Stuff; material::ASHES as usize] = [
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
/// What a forgotten beast may be made of when it is not flesh.
const FORGOTTEN_ODD: [Stuff; 6] = [
    Stuff::Obsidian,
    Stuff::Ice,
    Stuff::Salt,
    Stuff::Blood,
    Stuff::Smoke,
    Stuff::Gold,
];

#[allow(clippy::too_many_arguments)]
const fn def(
    name: &'static str,
    hide: &'static str,
    mythical: bool,
    cover: i32,
    hp: i32,
    (edge, blunt): (i32, i32),
    power: i32,
    attack: Option<MonsterAttack>,
    turned: &'static str,
    weakness: &'static str,
) -> StuffDef {
    StuffDef {
        name,
        hide,
        mythical,
        cover,
        hp,
        edge,
        blunt,
        power,
        fire: 100,
        attack,
        turned,
        weakness,
    }
}

impl Stuff {
    /// The ash a demon made of it falls apart into, none for flesh.
    pub fn ash(self) -> Option<MaterialId> {
        let kind = MYTHICAL.iter().position(|&s| s == self)?;
        Some(material::ash_of(kind as u16))
    }

    pub fn is_mythical(self) -> bool {
        self.def().mythical
    }

    pub fn def(self) -> StuffDef {
        let p = Some(MonsterAttack::Poison);
        match self {
            Stuff::Flesh => def(
                "flesh",
                "skin",
                false,
                0,
                100,
                (0, 0),
                100,
                None,
                "the hide holds",
                "",
            ),
            Stuff::Scale => def(
                "scale",
                "scales",
                false,
                1,
                100,
                (-10, 0),
                100,
                None,
                "the scales turn it",
                "",
            ),
            Stuff::Feather => def(
                "feather",
                "feathers",
                false,
                -1,
                100,
                (0, 0),
                100,
                None,
                "the feathers turn it",
                "",
            ),
            Stuff::Bone => def(
                "bone",
                "plates of bone",
                false,
                1,
                100,
                (0, 10),
                100,
                None,
                "the bone turns it",
                "",
            ),
            Stuff::Iron => def(
                "iron",
                "plates of iron",
                true,
                10,
                110,
                (-30, 20),
                125,
                None,
                "the blow rings off the iron",
                "its iron turns plain iron blades, and a crushing blow hurts it more than a blade",
            ),
            Stuff::Gold => def(
                "gold",
                "gold",
                true,
                3,
                110,
                (30, -20),
                100,
                None,
                "the blow sinks into soft gold",
                "its gold is soft, and a blade hurts it more than a crushing blow",
            ),
            Stuff::Obsidian => def(
                "obsidian",
                "black glass",
                true,
                9,
                100,
                (-20, 40),
                110,
                None,
                "the blow skids off the obsidian",
                "its obsidian is hard but shatters, and a crushing blow hurts it more than a blade",
            ),
            Stuff::Ice => def(
                "ice",
                "ice",
                true,
                7,
                90,
                (-10, 30),
                100,
                None,
                "the blow chips only frost",
                "its ice is hard but brittle, and a crushing blow hurts it more than a blade",
            ),
            Stuff::Salt => def(
                "salt",
                "crusted salt",
                true,
                6,
                110,
                (-10, 20),
                100,
                None,
                "the salt crumbles and holds",
                "its salt crumbles, and a crushing blow hurts it more than a blade",
            ),
            Stuff::Mist => def(
                "mist",
                "mist",
                true,
                0,
                35,
                (-50, 0),
                120,
                p,
                "the blow passes through the mist",
                "its mist parts around a blade, and a crushing blow hurts it more than a blade",
            ),
            Stuff::Smoke => def(
                "smoke",
                "smoke",
                true,
                0,
                40,
                (-50, 0),
                110,
                p,
                "the blow parts the smoke",
                "its smoke parts around a blade, and a crushing blow hurts it more than a blade",
            ),
            Stuff::Fire => StuffDef {
                fire: 150,
                ..def(
                    "fire",
                    "flame",
                    true,
                    2,
                    80,
                    (0, 0),
                    120,
                    Some(MonsterAttack::Fire),
                    "the blow scatters sparks",
                    "its flame gutters under blows, but it burns all it touches",
                )
            },
            Stuff::Shadow => def(
                "shadow",
                "shadow",
                true,
                1,
                50,
                (-30, 10),
                130,
                None,
                "the blow finds only shadow",
                "its shadow closes behind a blade, and a crushing blow hurts it more than a blade",
            ),
            Stuff::Blood => def(
                "blood",
                "living blood",
                true,
                2,
                70,
                (-20, 0),
                115,
                p,
                "the blood closes over the blow",
                "its blood spills freely",
            ),
        }
    }

    /// What a beast of `kind` that is not a demon may be made of.
    fn living(kind: BeastKind) -> &'static [Stuff] {
        match kind {
            BeastKind::Wyrm => &[Stuff::Scale, Stuff::Scale, Stuff::Scale, Stuff::Bone],
            BeastKind::Giant => &[Stuff::Flesh, Stuff::Flesh, Stuff::Bone],
            BeastKind::Roc => &[Stuff::Feather],
            BeastKind::Hydra => &[Stuff::Scale, Stuff::Scale, Stuff::Flesh],
            BeastKind::Titan => &[Stuff::Flesh, Stuff::Bone],
            BeastKind::Demon => &MYTHICAL,
        }
    }
}

/// Which beast: a lore megabeast by index, or a forgotten beast or demon
/// by the name it was given.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    Lore(u16, BeastKind),
    Forgotten(&'a str),
    Demon(&'a str),
}

impl Source<'_> {
    fn key(&self) -> u64 {
        match *self {
            Source::Lore(i, k) => 0x100 + u64::from(i) * 8 + k as u64,
            Source::Forgotten(n) => name_hash(n) | 1,
            Source::Demon(n) => name_hash(n) | 2,
        }
    }

    fn stuff(&self, rng: &mut Rng) -> Stuff {
        match *self {
            Source::Lore(_, kind) => {
                let from = Stuff::living(kind);
                from[rng.range_i32(0, from.len() as i32) as usize]
            }
            Source::Demon(_) => MYTHICAL[rng.range_i32(0, MYTHICAL.len() as i32) as usize],
            Source::Forgotten(_) => {
                if rng.chance(0.5) {
                    let living = [Stuff::Flesh, Stuff::Scale, Stuff::Bone];
                    living[rng.range_i32(0, 3) as usize]
                } else {
                    FORGOTTEN_ODD[rng.range_i32(0, FORGOTTEN_ODD.len() as i32) as usize]
                }
            }
        }
    }
}

fn name_hash(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    }) & !7
}

/// What a beast is made of: the same for the same beast in the same world.
pub fn stuff_of(seed: u64, source: Source) -> Stuff {
    source.stuff(&mut Rng::mixed(seed ^ FORM_SALT ^ source.key()))
}

/// A beast's body as the eye takes it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub stuff: Stuff,
    pub heads: u8,
    /// 0, or 2.
    pub wings: u8,
    pub eyes: &'static str,
    pub colour: &'static str,
    pub build: &'static str,
    /// A horn, spine or crest, if it has one.
    pub crest: Option<&'static str>,
    pub tail: Option<&'static str>,
}

const EYES: [&str; 8] = [
    "eyes like coals",
    "pale blind eyes",
    "a single huge unblinking eye",
    "eyes that burn yellow",
    "many small eyes in a ring",
    "eyes black and wet as pits",
    "slitted eyes that never close",
    "eyes the colour of old milk",
];
const BUILDS: [&str; 6] = [
    "massive",
    "gaunt",
    "sinuous",
    "hunched",
    "bloated",
    "long-limbed",
];
const CRESTS: [&str; 6] = [
    "curling horns",
    "a ridge of spines",
    "a crest of bone",
    "a crown of antlers",
    "tusks as long as a man",
    "a mane of barbs",
];
const TAILS: [&str; 4] = [
    "a lashing tail",
    "a barbed tail",
    "a tail thick as a trunk",
    "a long whipping tail",
];

fn colours(stuff: Stuff) -> &'static [&'static str] {
    match stuff {
        Stuff::Flesh => &["grey", "pallid", "mottled brown", "ruddy"],
        Stuff::Scale => &["black", "green", "rust-red", "ash-grey"],
        Stuff::Feather => &["black", "white", "storm-grey", "russet"],
        Stuff::Bone => &["yellowed", "bleached", "soot-black", "ivory"],
        Stuff::Iron => &["black", "rust-streaked", "blue-grey"],
        Stuff::Gold => &["gleaming", "tarnished", "bright"],
        Stuff::Obsidian => &["glossy black", "smoky", "red-veined"],
        Stuff::Ice => &["blue-white", "clear", "frost-grey"],
        Stuff::Salt => &["white", "grey-white", "crusted"],
        Stuff::Mist => &["pale", "grey", "shifting"],
        Stuff::Smoke => &["sooty", "oily black", "grey"],
        Stuff::Fire => &["red", "white-hot", "orange"],
        Stuff::Shadow => &["lightless", "deep", "inky"],
        Stuff::Blood => &["dark red", "crimson", "clotting"],
    }
}

/// The body of a beast, from the world's seed and which beast it is.
pub fn form_of(seed: u64, source: Source) -> Form {
    let mut rng = Rng::mixed(seed ^ FORM_SALT ^ source.key());
    let stuff = source.stuff(&mut rng);
    let kind = match source {
        Source::Lore(_, k) => Some(k),
        Source::Demon(_) => Some(BeastKind::Demon),
        Source::Forgotten(_) => None,
    };
    let heads = match kind {
        Some(BeastKind::Hydra) => rng.range_i32(3, 8) as u8,
        None => rng.range_i32(1, 4) as u8,
        _ => 1,
    };
    let wing_odds = match kind {
        Some(BeastKind::Roc) => 1.0,
        Some(BeastKind::Wyrm) => 0.7,
        Some(BeastKind::Demon) => 0.4,
        None => 0.3,
        _ => 0.0,
    };
    let wings = if rng.chance(wing_odds) { 2 } else { 0 };
    let pick = |rng: &mut Rng, from: &'static [&'static str]| {
        from[rng.range_i32(0, from.len() as i32) as usize]
    };
    let eyes = pick(&mut rng, &EYES);
    let colour = pick(&mut rng, colours(stuff));
    let build = pick(&mut rng, &BUILDS);
    let crest = rng.chance(0.6).then(|| pick(&mut rng, &CRESTS));
    let tail = (kind != Some(BeastKind::Giant) && rng.chance(0.7)).then(|| pick(&mut rng, &TAILS));
    Form {
        stuff,
        heads,
        wings,
        eyes,
        colour,
        build,
        crest,
        tail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u64 = 77;

    #[test]
    fn one_beast_is_always_the_same_and_two_of_a_kind_differ() {
        let of = |i| form_of(SEED, Source::Lore(i, BeastKind::Hydra));
        assert_eq!(of(3), of(3));
        let forms: Vec<Form> = (0..8).map(of).collect();
        let distinct = forms
            .iter()
            .enumerate()
            .filter(|&(i, f)| forms[..i].iter().all(|g| g != f))
            .count();
        assert!(distinct >= 6, "{distinct} distinct of 8 hydras");
        assert_ne!(
            form_of(SEED, Source::Lore(3, BeastKind::Hydra)),
            form_of(SEED + 1, Source::Lore(3, BeastKind::Hydra)),
            "the world's seed matters"
        );
        assert_eq!(
            form_of(SEED, Source::Demon("Zul of the deep")),
            form_of(SEED, Source::Demon("Zul of the deep"))
        );
    }

    #[test]
    fn the_form_names_the_same_stuff_as_the_stuff_alone() {
        for seed in 0..20 {
            for i in 0..6 {
                for kind in BeastKind::ALL {
                    let s = Source::Lore(i, kind);
                    assert_eq!(form_of(seed, s).stuff, stuff_of(seed, s));
                }
                let d = Source::Demon("Vek of the deep");
                assert_eq!(form_of(seed, d).stuff, stuff_of(seed, d));
            }
        }
    }

    #[test]
    fn living_beasts_stay_flesh_scale_feather_and_bone() {
        let living = [Stuff::Flesh, Stuff::Scale, Stuff::Feather, Stuff::Bone];
        for seed in 0..40 {
            for i in 0..12 {
                for kind in BeastKind::ALL {
                    let s = stuff_of(seed, Source::Lore(i, kind));
                    assert!(living.contains(&s), "{kind:?} {s:?}");
                    assert!(!s.is_mythical());
                }
            }
        }
        for seed in 0..40 {
            assert_eq!(
                stuff_of(seed, Source::Lore(0, BeastKind::Roc)),
                Stuff::Feather
            );
        }
    }

    #[test]
    fn demons_take_mythical_stuffs_and_forgotten_beasts_may() {
        let mut seen = Vec::new();
        for seed in 0..200 {
            let s = stuff_of(seed, Source::Demon("Gor of the deep"));
            assert!(s.is_mythical());
            if !seen.contains(&s) {
                seen.push(s);
            }
        }
        assert_eq!(seen.len(), MYTHICAL.len(), "every mythical stuff turns up");
        let odd = (0..200)
            .filter(|&s| stuff_of(s, Source::Forgotten("Ish")).is_mythical())
            .count();
        assert!((60..140).contains(&odd), "{odd} of 200 forgotten beasts");
    }

    #[test]
    fn a_body_of_mist_has_no_cover_and_few_hit_points_beside_iron() {
        let (mist, iron) = (Stuff::Mist.def(), Stuff::Iron.def());
        assert_eq!(mist.cover, 0);
        assert!(iron.cover >= 8);
        assert!(mist.hp * 2 < iron.hp);
        assert!(mist.edge <= -30 && iron.blunt > iron.edge);
        assert_eq!(Stuff::Fire.def().fire, 150);
        assert_eq!(Stuff::Fire.def().attack, Some(MonsterAttack::Fire));
    }

    /// Blades do badly against every odd stuff but soft gold, as the words
    /// on the beast say.
    #[test]
    fn a_blade_is_turned_by_every_hard_or_shifting_body_but_gold() {
        use Stuff::*;
        for stuff in [Scale, Iron, Obsidian, Ice, Salt, Mist, Smoke, Shadow, Blood] {
            assert!(stuff.def().edge < 0, "{stuff:?}");
        }
        let gold = Gold.def();
        assert!(gold.edge > 0 && gold.blunt < 0, "gold takes a blade");
    }

    #[test]
    fn each_kind_of_beast_has_its_own_heads_wings_and_tail() {
        let n: u16 = 400;
        let seen = |forms: Vec<Form>| {
            let winged = forms.iter().filter(|f| f.wings == 2).count();
            let tailed = forms.iter().filter(|f| f.tail.is_some()).count();
            let least = forms.iter().map(|f| f.heads).min().unwrap();
            let most = forms.iter().map(|f| f.heads).max().unwrap();
            (winged, tailed, (least, most))
        };
        let of = |kind| {
            seen(
                (0..n)
                    .map(|i| form_of(SEED, Source::Lore(i, kind)))
                    .collect(),
            )
        };
        let n = usize::from(n);
        let some_tails = |tailed: usize| tailed > n / 2 && tailed < n;

        let (winged, tailed, heads) = of(BeastKind::Hydra);
        assert_eq!((winged, heads), (0, (3, 7)));
        assert!(some_tails(tailed));
        let (winged, tailed, heads) = of(BeastKind::Giant);
        assert_eq!((winged, tailed, heads), (0, 0, (1, 1)));
        let (winged, tailed, heads) = of(BeastKind::Titan);
        assert_eq!((winged, heads), (0, (1, 1)));
        assert!(some_tails(tailed));
        let (winged, _, heads) = of(BeastKind::Roc);
        assert_eq!((winged, heads), (n, (1, 1)));
        let (wyrms, _, heads) = of(BeastKind::Wyrm);
        assert!(wyrms > n / 2 && wyrms < n, "{wyrms}");
        assert_eq!(heads, (1, 1));
        let (demons, _, heads) = of(BeastKind::Demon);
        assert!(demons > n / 4 && demons < n / 2 + n / 20, "{demons}");
        assert_eq!(heads, (1, 1));

        let names: Vec<String> = (0..n).map(|i| format!("Ish{i}")).collect();
        let (winged, tailed, heads) = seen(
            names
                .iter()
                .map(|s| form_of(SEED, Source::Forgotten(s)))
                .collect(),
        );
        assert!(winged > n / 5 && winged < n * 2 / 5, "{winged}");
        assert!(some_tails(tailed));
        assert_eq!(heads, (1, 3));
    }

    /// A body is not saved: it is worked out afresh from the seed and the
    /// beast. A change here would reshape the beasts of every saved world.
    #[test]
    fn a_beast_keeps_its_body_from_one_version_to_the_next() {
        let show = |source| {
            let f = form_of(SEED, source);
            format!(
                "{:?} {} {} {} / {} / {} / {:?} / {:?}",
                f.stuff, f.heads, f.wings, f.colour, f.build, f.eyes, f.crest, f.tail
            )
        };
        let got = [
            show(Source::Lore(0, BeastKind::Hydra)),
            show(Source::Lore(3, BeastKind::Wyrm)),
            show(Source::Lore(7, BeastKind::Titan)),
            show(Source::Forgotten("Ashvar, forgotten beast")),
            show(Source::Forgotten("Ulm, forgotten beast")),
            show(Source::Forgotten("Ongrel, forgotten beast")),
            show(Source::Demon("Zul of the deep")),
            show(Source::Demon("Vek of the deep")),
        ];
        assert_eq!(got.join("\n"), GOLDEN.join("\n"));
    }

    const GOLDEN: [&str; 8] = [
        "Scale 4 0 green / hunched / eyes the colour of old milk / Some(\"a crown of antlers\") / None",
        "Scale 1 2 green / gaunt / slitted eyes that never close / Some(\"a crest of bone\") / Some(\"a lashing tail\")",
        "Bone 1 0 ivory / sinuous / eyes like coals / None / Some(\"a barbed tail\")",
        "Blood 3 0 dark red / massive / eyes that burn yellow / Some(\"a crest of bone\") / Some(\"a barbed tail\")",
        "Obsidian 1 0 red-veined / hunched / eyes the colour of old milk / Some(\"a crest of bone\") / Some(\"a long whipping tail\")",
        "Blood 3 0 dark red / massive / eyes the colour of old milk / Some(\"a crown of antlers\") / Some(\"a barbed tail\")",
        "Ice 1 2 blue-white / gaunt / a single huge unblinking eye / Some(\"a crest of bone\") / None",
        "Mist 1 0 shifting / hunched / eyes the colour of old milk / Some(\"a crest of bone\") / Some(\"a lashing tail\")",
    ];
}
