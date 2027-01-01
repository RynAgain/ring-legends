//! The page that tells what a great monster is: its name and kind, what
//! it is made of, how it is built, how strong and how dangerous it is, and
//! what is written of it. The words are put together from many parts, picked
//! by the beast's own seed, so one beast always reads the same and two of
//! one kind do not (see 06 and 10).

use sim::{
    DAY_TICKS, Form, Monster, MonsterAttack, MonsterBreed, Names, Rng, Source, Stuff, Subject,
    form_of, plain,
};

const LORE_SALT: u64 = 0x3a9d_61c7_e5b2_804f;
/// The most deeds from the chronicle the page quotes.
const DEEDS: usize = 2;
/// Kills that make the page lead with the beast's bloody past.
const BLOODY: u16 = 4;
/// Harm that kills a citizen, near enough, for the size in words.
const CITIZEN_HARM: i32 = 6;

/// Which great monster a page is about: one on the map, or one of the
/// world's lore whether or not it is here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Great {
    Monster(u32),
    Lore(u16),
}

/// Everything the words are made from.
pub(crate) struct Brief {
    /// "Gharrow the Wyrm", as it is headed.
    pub name: String,
    /// What it is called in the text.
    short: String,
    /// "wyrm", "forgotten beast", "demon".
    pub kind: String,
    key: u64,
    form: Form,
    body: Monster,
    /// It fights with its fists and not its teeth.
    fists: bool,
    lore: Option<LoreFacts>,
    /// Days into the colony's life it came, for a beast that is not in
    /// the world's lore.
    came_day: Option<u64>,
    deeds: Vec<String>,
}

struct LoreFacts {
    woke: i32,
    lair: (u32, u32),
    kills: u16,
    bound: bool,
    freed: Option<i32>,
    slain: Option<i32>,
}

#[derive(Clone, PartialEq, Eq)]
enum Voice {
    Witness(String),
    Chronicler,
    Legend,
}

fn fnv(text: &str, salt: u64) -> u64 {
    text.bytes().fold(salt ^ 0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The brief of a beast of the world's lore.
pub(crate) fn brief_of_lore(names: &Names, id: u16) -> Option<Brief> {
    let b = names.people.lore.beasts.get(usize::from(id))?;
    let seed = names.history_seed;
    let deeds = names
        .people
        .history
        .about(Subject::Beast(id), |s| {
            names.settlements[usize::from(s)].faction
        })
        .into_iter()
        .rev()
        .take(DEEDS)
        .rev()
        .map(|e| plain(&e.sentence(names)))
        .collect();
    Some(Brief {
        name: b.title(),
        short: b.name.clone(),
        kind: b.kind.def().name.to_lowercase(),
        key: u64::from(id) ^ fnv(&b.name, LORE_SALT),
        form: form_of(seed, Source::Lore(id, b.kind)),
        body: Monster::of_lore(seed, id, b.title(), b.kind),
        fists: b.kind.has_fists(),
        lore: Some(LoreFacts {
            woke: b.woke,
            lair: b.lair,
            kills: b.kills,
            bound: b.layer > 0,
            freed: b.freed,
            slain: b.slain,
        }),
        came_day: None,
        deeds,
    })
}

/// The brief of a beast on the map: lore beasts by their lore, a forgotten
/// beast or a demon by its name. None for cavern fauna.
pub(crate) fn brief_of_monster(names: &Names, m: &Monster) -> Option<Brief> {
    let seed = names.history_seed;
    let (source, kind) = match m.breed {
        MonsterBreed::Megabeast(id) => return brief_of_lore(names, id),
        MonsterBreed::Forgotten => (Source::Forgotten(&m.name), "forgotten beast"),
        MonsterBreed::Demon => (Source::Demon(&m.name), "demon"),
        _ => return None,
    };
    let short = m
        .name
        .split([',', ' '])
        .next()
        .unwrap_or(&m.name)
        .to_string();
    Some(Brief {
        name: m.name.clone(),
        short,
        kind: kind.to_string(),
        key: fnv(&m.name, LORE_SALT),
        form: form_of(seed, source),
        body: m.clone(),
        fists: false,
        lore: None,
        came_day: Some(m.came / DAY_TICKS),
        deeds: Vec::new(),
    })
}

/// The page's words, a paragraph each. `witness` is the citizen who saw
/// the beast first, if the page opens as it arrives.
pub(crate) fn describe(seed: u64, brief: &Brief, witness: Option<&str>) -> Vec<String> {
    let mut rng = Rng::mixed(seed ^ LORE_SALT ^ brief.key);
    let mut voices = vec![Voice::Chronicler, Voice::Legend];
    if let Some(w) = witness {
        voices.push(Voice::Witness(w.to_string()));
    }
    let voice = voices.swap_remove(rng.range_i32(0, voices.len() as i32) as usize);
    let bloody = brief.lore.as_ref().is_some_and(|l| l.kills >= BLOODY);
    let fresh = brief.lore.as_ref().is_none_or(|l| l.kills == 0);
    let mut order = [0usize, 1, 2];
    for i in (1..order.len()).rev() {
        order.swap(i, rng.range_i32(0, i as i32 + 1) as usize);
    }
    let front = if bloody {
        Some(2)
    } else if fresh {
        Some(0)
    } else {
        None
    };
    if let Some(f) = front {
        let at = order.iter().position(|&s| s == f).unwrap_or(0);
        order.swap(0, at);
    }
    let mut out = vec![opening(&mut rng, brief, &voice)];
    for section in order {
        out.extend(match section {
            0 => anatomy(&mut rng, brief),
            1 => power(&mut rng, brief),
            _ => history(&mut rng, brief),
        });
    }
    out
}

pub(crate) fn pick<'a>(rng: &mut Rng, from: &[&'a str]) -> &'a str {
    from[rng.range_i32(0, from.len() as i32) as usize]
}

pub(crate) fn cap(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

pub(crate) fn a_or_an(word: &str) -> String {
    let an = word.starts_with(['a', 'e', 'i', 'o', 'u']);
    format!("{} {word}", if an { "an" } else { "a" })
}

pub(crate) fn number(n: i32) -> String {
    const WORDS: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    usize::try_from(n)
        .ok()
        .and_then(|i| WORDS.get(i))
        .map_or_else(|| n.to_string(), |w| (*w).to_string())
}

/// What the first sign of it was.
fn sign(stuff: Stuff, winged: bool) -> &'static [&'static str] {
    match stuff {
        Stuff::Iron | Stuff::Gold | Stuff::Obsidian | Stuff::Salt => &[
            "the ground shook under a tread too heavy for any living thing",
            "the picks rang in their racks as something enormous drew near",
            "a grinding, scraping sound rolled up the stone",
        ],
        Stuff::Mist | Stuff::Smoke | Stuff::Shadow => &[
            "a cold grey drift crept over the floor and the lamps guttered",
            "the light went thin and the air tasted of nothing at all",
            "every flame dimmed at once and a hush fell",
        ],
        Stuff::Fire => &[
            "the air shimmered and the stone began to tick with heat",
            "a red glow rose and the dust smouldered where it lay",
        ],
        Stuff::Ice => &[
            "frost raced over the walls and every breath smoked",
            "a bitter cold fell and the water in the barrels cracked",
        ],
        Stuff::Blood => &[
            "a smell of hot copper came ahead of it",
            "the floor grew slick and red where it passed",
        ],
        _ if winged => &[
            "a vast shadow slid over the ground and the animals fell silent",
            "the sky darkened with the beat of great wings",
        ],
        _ => &[
            "a roar rolled down the passages and the dogs began to howl",
            "the beasts of the field bolted, and then the earth trembled",
        ],
    }
}

fn opening(rng: &mut Rng, b: &Brief, voice: &Voice) -> String {
    let c = pick(rng, sign(b.form.stuff, b.form.wings > 0));
    let (n, k) = (&b.name, &b.kind);
    let kind = a_or_an(k);
    let short = &b.short;
    let who = if b.lore.is_some() {
        b.name.clone()
    } else {
        format!("{n}, {kind}")
    };
    match voice {
        Voice::Witness(w) => match rng.range_i32(0, 4) {
            0 => {
                format!("{w} ran in white-faced and said that {c}, and that {who}, had come.")
            }
            1 => format!(
                "\"{n}!\" shouted {w}, who had seen it first. {}, and then there it stood: {kind}.",
                cap(c)
            ),
            2 => format!("It was {w} who raised the alarm: {c}, and out of it came {who}."),
            _ => format!(
                "{w} was at the edge of the works when {c}. By the time the others looked, {short} the {k} was among them."
            ),
        },
        Voice::Chronicler => match rng.range_i32(0, 4) {
            0 => {
                format!("The chronicle will say that {c}, and that {who}, came to the fort.")
            }
            1 => format!("Let it be set down: {c}. {who}, had arrived."),
            2 => format!("{n} has come. First {c}; then the {k} itself."),
            _ => format!(
                "Of that day the record is plain: {c}, and {who}, stood where none had looked for it."
            ),
        },
        Voice::Legend if b.lore.is_some() => match rng.range_i32(0, 3) {
            0 => format!("The old tales told of {who}. They were true: {c}."),
            1 => format!("Every grandmother's story of {short} the {k} came true when {c}."),
            _ => format!("They sang of {n} in the old songs and nobody believed it, until {c}."),
        },
        Voice::Legend => match rng.range_i32(0, 3) {
            0 => format!("Miners' whispers of something in the deep proved true when {c}: {who}."),
            1 => format!(
                "What the old tales feared below has risen. {}, and {who}, is here.",
                cap(c)
            ),
            _ => format!("It was only a story, until {c}. {who}, walks the fort."),
        },
    }
}

/// The stuff in words: its colour and what it is.
fn matter(f: &Form) -> String {
    let d = f.stuff.def();
    if d.mythical {
        format!("{} {}", f.colour, d.name)
    } else {
        format!("{} {}", f.colour, d.hide)
    }
}

fn flavour(stuff: Stuff) -> &'static [&'static str] {
    match stuff {
        Stuff::Flesh => &["Its hide is thick and scarred.", "It stinks of old meat."],
        Stuff::Scale => &[
            "Its scales overlap like a mail shirt.",
            "Its scales scrape and click as it moves.",
        ],
        Stuff::Feather => &[
            "Its feathers are as long as spears.",
            "Every feather ends in a hooked quill.",
        ],
        Stuff::Bone => &[
            "Plates of bone grow over it like armour.",
            "It clatters faintly as it moves.",
        ],
        Stuff::Iron => &[
            "It rings like a struck anvil when it moves.",
            "Its joints grind and its footfalls shake the stone.",
        ],
        Stuff::Gold => &[
            "It glitters in the lamplight, and heavily, like a stolen treasury.",
            "It is soft, bright and monstrously heavy.",
        ],
        Stuff::Obsidian => &[
            "Its edges are sharp enough to cut the air.",
            "It shows the lamps back in its black glass.",
        ],
        Stuff::Ice => &[
            "Its breath hangs in the air and frost grows under it.",
            "It creaks and splinters as it walks.",
        ],
        Stuff::Salt => &[
            "Salt falls from it as it walks and the ground is white behind it.",
            "It glitters with crystals and smells of the sea.",
        ],
        Stuff::Mist => &[
            "It does not walk but drifts, and swallows what it passes through.",
            "It has no edge to it; it thickens and thins as it comes.",
        ],
        Stuff::Smoke => &[
            "It rolls over the ground and chokes what it touches.",
            "It coils and unravels, and stings the eyes.",
        ],
        Stuff::Fire => &[
            "It burns where it stands and the floor glows under it.",
            "Smoke streams from it and the air wavers.",
        ],
        Stuff::Shadow => &[
            "It drinks the light and the dark follows it in.",
            "Where it stands, the lamps seem far away.",
        ],
        Stuff::Blood => &[
            "It runs and pools and drags itself together again.",
            "It drips as it moves and the floor stays wet.",
        ],
    }
}

fn anatomy(rng: &mut Rng, b: &Brief) -> Vec<String> {
    let f = &b.form;
    let (n, short) = (&b.name, &b.short);
    let made = matter(f);
    let d = f.stuff.def();
    let shape = a_or_an(&format!("{} {}", f.build, b.kind));
    let lead = match rng.range_i32(0, 5) {
        0 => format!("{n} is {shape}, its body {made}."),
        1 => format!("{short} is made of {made}, shaped like {shape}."),
        2 => format!("It is {shape}, and all of it is {made}."),
        3 => format!(
            "{short} stands {}, {shape} of {made}.",
            pick(
                rng,
                &[
                    "hunched and huge",
                    "taller than the lintels",
                    "dark against the walls"
                ]
            )
        ),
        _ => format!("Whatever else it is, {short} is made of {made}: {shape}."),
    };
    let mut parts: Vec<String> = Vec::new();
    parts.push(if f.heads == 1 {
        pick(rng, &["a single great head", "one huge head"]).to_string()
    } else {
        let necks = pick(
            rng,
            &[
                "necks thick as oaks",
                "long snaking necks",
                "necks writhing like roots",
            ],
        );
        format!("{} heads on {necks}", number(i32::from(f.heads)))
    });
    if f.wings > 0 {
        parts.push(
            pick(
                rng,
                &[
                    "two vast wings that blot out the lamps",
                    "a pair of wings wide as a barn",
                    "huge ragged wings folded on its back",
                ],
            )
            .to_string(),
        );
    }
    parts.push(f.eyes.to_string());
    if let Some(c) = f.crest {
        parts.push(c.to_string());
    }
    if let Some(t) = f.tail {
        parts.push(t.to_string());
    }
    for i in (1..parts.len()).rev() {
        parts.swap(i, rng.range_i32(0, i as i32 + 1) as usize);
    }
    let have = |rng: &mut Rng| {
        pick(
            rng,
            &["It has", "It bears", "Look at it and you see", "It shows"],
        )
    };
    let mut text = lead;
    let split = parts.len() >= 4 && rng.chance(0.5);
    let tail = if split {
        parts.split_off(parts.len() / 2)
    } else {
        Vec::new()
    };
    for chunk in [parts, tail].into_iter().filter(|c| !c.is_empty()) {
        let (last, rest) = chunk.split_last().unwrap();
        let list = if rest.is_empty() {
            last.clone()
        } else {
            format!("{} and {last}", rest.join(", "))
        };
        text += &format!(" {} {list}.", have(rng));
    }
    if d.mythical || rng.chance(0.6) {
        text += &format!(" {}", pick(rng, flavour(f.stuff)));
    }
    vec![text]
}

fn power(rng: &mut Rng, b: &Brief) -> Vec<String> {
    let m = &b.body;
    let short = &b.short;
    let folk = ((i32::from(m.size) + CITIZEN_HARM / 2) / CITIZEN_HARM).max(1);
    let (who, worth) = if folk == 1 {
        ("one citizen".to_string(), "one citizen's".to_string())
    } else {
        (
            format!("{} citizens", number(folk)),
            format!("{} citizens'", number(folk)),
        )
    };
    let size = match rng.range_i32(0, 3) {
        0 => format!("It can take as much harm as {who} together"),
        1 => format!("It would take the harm that kills {who} to bring it down"),
        _ => format!("{} worth of wounds would be needed to end it", cap(&worth)),
    };
    let strength = match m.power {
        ..200 => pick(
            rng,
            &[
                "it hits no harder than a strong man",
                "its blows are those of a brawler",
            ],
        ),
        200..400 => pick(
            rng,
            &[
                "it hits as hard as an armed man",
                "each blow falls like a beam",
            ],
        ),
        400..700 => pick(rng, &["every blow maims", "its blows leave deep wounds"]),
        _ => pick(
            rng,
            &[
                "two blows can kill a citizen",
                "its blows go through iron armour",
            ],
        ),
    };
    let hide = match m.hide {
        ..1 => pick(
            rng,
            &[
                "it has no hide to speak of",
                "there is next to no hide on it",
            ],
        ),
        1..3 => pick(
            rng,
            &[
                "its hide is no better than leather",
                "its hide would not turn a good blow",
            ],
        ),
        3..6 => pick(
            rng,
            &[
                "its hide takes the weight out of a blow",
                "its hide is thick enough to turn a fist",
            ],
        ),
        _ => pick(
            rng,
            &[
                "its hide is as hard as an iron helm",
                "its hide turns fists and plain wooden weapons",
            ],
        ),
    };
    let mut hits: Vec<&str> = Vec::new();
    for a in &m.attacks {
        hits.push(match a {
            MonsterAttack::Bite if b.fists => pick(rng, &["pounds with its fists", "crushes"]),
            MonsterAttack::Bite => pick(rng, &["bites", "rends with its teeth"]),
            MonsterAttack::Fire => pick(rng, &["breathes fire", "spews flame"]),
            MonsterAttack::Poison => pick(rng, &["poisons", "spits a bleeding venom"]),
        });
    }
    let hits = match hits.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => (*last).to_string(),
        None => "strikes".to_string(),
    };
    let limbs = if m.limbs > 1 {
        format!(
            " It can strike {} citizens in one beat.",
            number(i32::from(m.limbs))
        )
    } else {
        String::new()
    };
    let mut facts = vec![
        format!("{}.", size),
        format!("{}.", cap(strength)),
        format!("{}.", cap(hide)),
        format!("{} {hits}.{limbs}", pick(rng, &["It", short.as_str()])),
    ];
    for i in (1..facts.len()).rev() {
        facts.swap(i, rng.range_i32(0, i as i32 + 1) as usize);
    }
    facts.push(threat(rng, b));
    vec![facts.join(" ")]
}

/// How bad it is, and what the stuff does about that.
fn threat(rng: &mut Rng, b: &Brief) -> String {
    let line = match b.body.power {
        500.. => pick(
            rng,
            &[
                "It will kill any citizen it reaches; only a full squad in armour can face it",
                "No citizen who meets it alone will live, and a squad must be armed and armoured to stand against it",
                "It is death to anyone it reaches; send a full squad in armour or hide",
            ],
        ),
        300..500 => pick(
            rng,
            &[
                "It will kill a citizen in a few blows; face it with an armoured squad",
                "It is deadly to the unarmoured, and a squad should meet it together",
            ],
        ),
        _ => pick(
            rng,
            &[
                "It can kill a citizen, but a well-armed squad should bring it down",
                "It is dangerous, though not past what a good squad can do",
            ],
        ),
    };
    let weak = b.form.stuff.def().weakness;
    if weak.is_empty() {
        format!("{line}.")
    } else {
        format!("{line}; but {weak}.")
    }
}

fn history(rng: &mut Rng, b: &Brief) -> Vec<String> {
    let short = &b.short;
    let mut out = Vec::new();
    if let Some(l) = &b.lore {
        let place = if l.bound {
            format!(
                "bound in a cavern under the lands near {}, {}",
                l.lair.0, l.lair.1
            )
        } else {
            format!("in the wilds near {}, {}", l.lair.0, l.lair.1)
        };
        let woke = if l.bound {
            format!("{short} lay {place} from year {}", l.woke)
        } else {
            format!("{short} woke in year {} {place}", l.woke)
        };
        let freed = l
            .freed
            .map(|y| format!(" It broke out of its cavern in year {y}."))
            .unwrap_or_default();
        let slain = l
            .slain
            .map(|y| format!(" It was slain in year {y}."))
            .unwrap_or_default();
        let kills = match l.kills {
            0 => pick(
                rng,
                &[
                    "It has killed no one the chronicles name.",
                    "No death is yet laid at its door.",
                ],
            )
            .to_string(),
            1 => "It has killed one.".to_string(),
            n if n >= BLOODY => format!(
                "{} {n} are dead by its hand, and the count is not closed.",
                pick(
                    rng,
                    &[
                        "Blood goes before it:",
                        "The dead lie behind it:",
                        "Its past is red:"
                    ]
                )
            ),
            n => format!(
                "{} {n}.",
                pick(rng, &["Its tally of the dead stands at", "It has killed"])
            ),
        };
        let text = if l.kills >= BLOODY {
            format!("{kills} {woke}.{freed}{slain}")
        } else {
            format!("{woke}.{freed}{slain} {kills}")
        };
        out.push(text);
        if !b.deeds.is_empty() {
            let lead = pick(
                rng,
                &[
                    "The chronicles record:",
                    "The histories say:",
                    "Of its deeds, it is written:",
                ],
            );
            out.push(format!("{lead} {}", b.deeds.join(" ")));
        }
    } else {
        let day = b.came_day.unwrap_or(0);
        let how = if b.kind == "demon" {
            pick(
                rng,
                &[
                    "It climbed up out of the deep when the dig reached it",
                    "It rose from the deep realm when the miners broke through",
                ],
            )
        } else {
            pick(
                rng,
                &[
                    "It woke when the miners broke into the deep caverns",
                    "It stirred when the digging reached its cavern",
                ],
            )
        };
        let nothing = pick(
            rng,
            &[
                "Nothing is written of it",
                "No chronicle names it",
                "No tale tells of it before this",
            ],
        );
        out.push(format!(
            "{how}, on day {} of the colony. {nothing}.",
            day + 1
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Atlas, BeastKind};

    fn atlas() -> Atlas {
        Atlas::generate(5, 65)
    }

    fn ready(a: &Atlas) -> Vec<Brief> {
        let names = crate::legends::names_of_atlas(a);
        (0..names.people.lore.beasts.len() as u16)
            .filter_map(|i| brief_of_lore(&names, i))
            .collect()
    }

    fn words(seed: u64, b: &Brief, w: Option<&str>) -> String {
        describe(seed, b, w).join("\n")
    }

    #[test]
    fn one_beast_always_reads_the_same() {
        let a = atlas();
        let seed = a.history_seed;
        for b in ready(&a) {
            assert_eq!(
                words(seed, &b, Some("Urist")),
                words(seed, &b, Some("Urist"))
            );
            assert_eq!(words(seed, &b, None), words(seed, &b, None));
        }
    }

    #[test]
    fn two_beasts_of_one_kind_and_one_stuff_read_differently() {
        let a = atlas();
        let seed = a.history_seed;
        let all = ready(&a);
        let mut pairs = 0;
        for (i, x) in all.iter().enumerate() {
            for y in &all[i + 1..] {
                if x.kind == y.kind && x.form.stuff == y.form.stuff {
                    pairs += 1;
                    assert_ne!(
                        words(seed, x, None),
                        words(seed, y, None),
                        "{} {}",
                        x.name,
                        y.name
                    );
                }
            }
        }
        assert!(pairs > 0, "the world had no two alike to compare");
    }

    #[test]
    fn many_beasts_use_many_openings() {
        let a = atlas();
        let seed = a.history_seed;
        let firsts: std::collections::BTreeSet<String> = ready(&a)
            .iter()
            .map(|b| {
                let text = describe(seed, b, Some("Urist"))[0].replace(&b.name, "N");
                text.chars().take(14).collect()
            })
            .collect();
        assert!(firsts.len() >= 4, "{firsts:?}");
    }

    #[test]
    fn every_page_holds_the_name_kind_stuff_attacks_and_threat() {
        let a = atlas();
        let seed = a.history_seed;
        for b in ready(&a) {
            for w in [None, Some("Urist")] {
                let text = words(seed, &b, w);
                assert!(text.is_ascii(), "{text}");
                assert!(text.contains(&b.short), "name in {text}");
                assert!(text.contains(&b.kind), "kind {} in {text}", b.kind);
                assert!(text.contains(b.form.colour), "stuff in {text}");
                assert!(text.contains(b.form.eyes), "anatomy in {text}");
                assert!(
                    text.contains("citizen") && (text.contains("squad") || text.contains("face")),
                    "threat in {text}"
                );
                let weak = b.form.stuff.def().weakness;
                if !weak.is_empty() {
                    assert!(text.contains(weak), "weakness {weak} in {text}");
                }
                for att in &b.body.attacks {
                    let any: &[&str] = match att {
                        MonsterAttack::Bite if b.fists => &["pounds with its fists", "crushes"],
                        MonsterAttack::Bite => &["bites", "rends with its teeth"],
                        MonsterAttack::Fire => &["breathes fire", "spews flame"],
                        MonsterAttack::Poison => &["poisons", "spits a bleeding venom"],
                    };
                    assert!(any.iter().any(|w| text.contains(w)), "{att:?} in {text}");
                }
                if let Some(l) = &b.lore {
                    assert!(text.contains(&l.woke.to_string()) || text.contains("year"));
                }
            }
        }
    }

    /// A page for every beast of the world and for demons of every stuff.
    fn all_stuffs(a: &Atlas) -> Vec<Brief> {
        let seed = a.history_seed;
        let mut all = ready(a);
        for i in 0..60 {
            let kind = BeastKind::Demon;
            let mut b = ready(a).remove(0);
            b.form = form_of(seed, Source::Lore(i, kind));
            b.body = Monster::of_lore(seed, i, b.name.clone(), kind);
            b.key = u64::from(i);
            b.fists = false;
            all.push(b);
        }
        all
    }

    #[test]
    fn what_a_page_says_of_weapons_is_what_the_numbers_do() {
        use sim::{ItemKind, MaterialId, Quality, material as m, points_on_beast};
        let a = atlas();
        let mut stuffs = std::collections::BTreeSet::new();
        for b in all_stuffs(&a) {
            let stuff = b.form.stuff;
            stuffs.insert(stuff.def().name);
            let text = words(a.history_seed, &b, None);
            let does = |kind, metal: MaterialId| {
                points_on_beast(kind, metal, Quality::Plain, b.body.hide, stuff)
            };
            assert_eq!(
                text.contains("turns plain iron blades"),
                does(ItemKind::Sword, m::IRON_BAR) == 0,
                "{text}"
            );
            let [sword, hammer] = [ItemKind::Sword, ItemKind::Hammer].map(|k| does(k, m::IRON_BAR));
            let crush = text.contains("a crushing blow hurts it more than a blade");
            let blade = text.contains("a blade hurts it more than a crushing blow");
            assert_eq!(crush, hammer > sword, "{hammer} {sword} {text}");
            assert_eq!(blade, sword > hammer, "{hammer} {sword} {text}");
            if text.contains("plain wooden weapons") {
                assert_eq!(does(ItemKind::Sword, m::WOOD), 0, "{text}");
                assert_eq!(does(ItemKind::Spear, m::WOOD), 0, "{text}");
            }
        }
        for stuff in [
            "iron", "gold", "obsidian", "ice", "salt", "mist", "smoke", "fire", "shadow", "blood",
        ] {
            assert!(stuffs.contains(stuff), "no page of {stuff}: {stuffs:?}");
        }
    }

    #[test]
    fn a_forgotten_beast_and_a_demon_get_pages_with_no_lore() {
        let a = atlas();
        let seed = a.history_seed;
        let names = crate::legends::names_of_atlas(&a);
        for (breed, name) in [
            (MonsterBreed::Forgotten, "Zulmor, forgotten beast"),
            (MonsterBreed::Demon, "Gorvek of the deep"),
        ] {
            let mut m = Monster::of_lore(seed, 0, name.to_string(), BeastKind::Wyrm);
            m.breed = breed;
            m.name = name.to_string();
            let b = brief_of_monster(&names, &m).unwrap();
            let text = words(seed, &b, Some("Urist"));
            assert!(text.contains(&b.short) && text.contains(&b.kind), "{text}");
            assert!(text.contains("day"), "{text}");
            let told = describe(seed, &b, None);
            assert!(
                told[1].contains(b.form.eyes),
                "a beast with no past leads with its body: {told:?}"
            );
        }
    }

    #[test]
    fn the_facts_shape_the_prose() {
        let a = atlas();
        let seed = a.history_seed;
        let mut b = ready(&a).remove(0);
        if let Some(l) = b.lore.as_mut() {
            l.kills = BLOODY + 2;
        }
        let text = describe(seed, &b, None);
        let pos = text
            .iter()
            .position(|p| p.contains("dead by its hand"))
            .unwrap();
        assert!(pos <= 1, "a bloody past leads: {text:?}");
        if let Some(l) = b.lore.as_mut() {
            l.kills = BLOODY;
        }
        let text = describe(seed, &b, None);
        let pos = text
            .iter()
            .position(|p| p.contains("dead by its hand"))
            .unwrap();
        assert!(pos <= 1, "four dead is a bloody past: {text:?}");
        for other in ready(&a) {
            let mut other = other;
            if let Some(l) = other.lore.as_mut() {
                l.kills = BLOODY;
            }
            let text = describe(seed, &other, None);
            assert!(text[1].contains("dead by its hand"), "{text:?}");
        }
        let heard = ready(&a)
            .iter()
            .any(|b| describe(seed, b, Some("Urist")).join(" ").contains("Urist"));
        assert!(heard, "some beast is told by the one who saw it");
        b.body.size = 6;
        assert!(
            describe(seed, &b, None).join(" ").contains("one citizen")
                && !describe(seed, &b, None).join(" ").contains("one citizens"),
            "one citizen, not one citizens"
        );
        if let Some(l) = b.lore.as_mut() {
            l.kills = 0;
        }
        let text = describe(seed, &b, None);
        assert!(
            text[1].contains(b.form.eyes),
            "a fresh beast leads with its strangeness: {text:?}"
        );
    }
}
