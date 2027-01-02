//! Creatures in play (see 10). A monster is one creature on the map with
//! its own body, hide and attacks, fought through the same blows as
//! raiders: squads and able citizens go for it and it goes for the nearest
//! citizen. Cavern fauna wake when a cavern layer is first opened and stay
//! near where they woke. The great ones are a megabeast that comes from
//! its lair, a forgotten beast woken in the deepest cavern, and the demon
//! that comes up when the deep realm is broken into; a megabeast or a
//! forgotten beast only comes while no other great monster is about.

use super::animals::AnimalId;
use super::animals::{DIRECTIONS, step_toward};
use super::beastform::{Source, Stuff, stuff_of};
use super::blows::{Kit, Outcome, Stats, Who, resolve, striking_word};
use super::body::BEAST_PART;
use super::director::Spend;
use super::fight::{beside, distance, near};
use super::prowl::{Hunter, Killer, Prey, Quarry};
use super::{AlertLevel, Blow, Body, CitizenId, LIFT_TICKS, MOVE_TICKS, STRIKE_TICKS, World};
use crate::DeathCause;
use crate::lore::Holder;
use crate::worldgen::deeds::{BEAST_REACH, beast_freed_at, cells_apart};
use crate::{
    Allegiance, Area, BeastKind, BodyPart, DAY_TICKS, DEEP_LEVELS, Death, Event, Happened,
    LifeStage, Pos, Rng, SIGHT, Wound, material,
};

/// Ticks between a monster's decisions.
const THINK: u64 = 5;
/// Steps of one wander of a great monster with no one in sight.
const ROAM: (i32, i32) = (6, 14);
/// Tiles cavern fauna wander from where they woke.
pub(super) const LEASH: i32 = 12;
/// Ticks a monster stands over an animal it killed.
pub(super) const EAT_TICKS: u32 = 30;
/// Days a megabeast stays before it goes home.
const STAY_DAYS: u64 = 4;
/// Chance a newly opened cavern wakes a forgotten beast.
const FORGOTTEN_ODDS: f32 = 0.5;
/// Daily chance a megabeast of menace 10 comes to a colony in its reach.
const ARRIVE_ODDS: f32 = 0.0015;
/// Arrival odds are this many times higher when the colony holds an
/// artifact.
const ARTIFACT_LURE: f32 = 3.0;
/// An unsquadded citizen with this much harm runs rather than fights.
const LIGHT_WOUND: u8 = 2;
const FAUNA_SALT: u64 = 0x2b99_6f1d_a3c5_e741;
const FORGOTTEN_SALT: u64 = 0x7f4a_7c15_9e37_79b9;
const WANDER_SALT: u64 = 0x3c6e_f372_fe94_f82b;
const ARRIVE_SALT: u64 = 0x1d8e_4e27_c47b_ef03;
const DEEP_SALT: u64 = 0x94d0_49bb_1331_11eb;
const BLOW_SALT: u64 = 0x6c07_8965_cc9e_d1f3;
const GIANT_BLOW_SALT: u64 = 0x2f4a_91d3_57b0_e6c5;
const SYLLABLES: [&str; 12] = [
    "zul", "mor", "kra", "ish", "ul", "dra", "gor", "vek", "nox", "thar", "ghol", "rum",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MonsterAttack {
    Bite,
    /// Burns what it strikes and lights the tile.
    Fire,
    /// A wound that bleeds.
    Poison,
}

impl MonsterAttack {
    fn verb(self, fists: bool) -> &'static str {
        match self {
            MonsterAttack::Bite if fists => "pounds",
            MonsterAttack::Bite => "bites",
            MonsterAttack::Fire => "breathes fire on",
            MonsterAttack::Poison => "poisons",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MonsterBreed {
    CaveSpider,
    CaveCrawler,
    /// A megabeast of the world's lore, by index in `Lore.beasts`.
    Megabeast(u16),
    Forgotten,
    Demon,
}

impl MonsterBreed {
    /// Cavern fauna: weak, and they keep to where they woke.
    pub fn is_fauna(self) -> bool {
        matches!(self, MonsterBreed::CaveSpider | MonsterBreed::CaveCrawler)
    }

    pub fn name(self) -> &'static str {
        match self {
            MonsterBreed::CaveSpider => "cave spider",
            MonsterBreed::CaveCrawler => "cave crawler",
            MonsterBreed::Megabeast(_) => "megabeast",
            MonsterBreed::Forgotten => "forgotten beast",
            MonsterBreed::Demon => "demon",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Monster {
    pub id: u32,
    pub breed: MonsterBreed,
    pub name: String,
    pub body: Body,
    /// Harm that kills it.
    pub size: u8,
    /// Percent of a fist's damage each blow does.
    pub power: i32,
    /// Cover on every part.
    pub hide: i32,
    /// Blows it can land on different citizens in one beat.
    pub limbs: u8,
    pub attacks: Vec<MonsterAttack>,
    pub pos: Pos,
    /// Remaining steps in reverse order: the next step is the last element.
    pub path: Vec<Pos>,
    pub move_cooldown: u32,
    pub lair: Pos,
    /// The tick it came.
    pub came: u64,
}

impl Monster {
    fn new(breed: MonsterBreed, name: String, at: Pos, came: u64) -> Monster {
        Monster {
            id: 0,
            breed,
            name,
            body: Body::default(),
            size: 4,
            power: 150,
            hide: 0,
            limbs: 1,
            attacks: vec![MonsterAttack::Bite],
            pos: at,
            path: Vec::new(),
            move_cooldown: 0,
            lair: at,
            came,
        }
    }

    pub(super) fn cave_spider(at: Pos, came: u64) -> Monster {
        let mut m = Monster::new(MonsterBreed::CaveSpider, "Cave spider".into(), at, came);
        m.attacks = vec![MonsterAttack::Poison];
        m.size = 3;
        m.limbs = 2;
        m
    }

    fn cave_crawler(at: Pos, came: u64) -> Monster {
        let mut m = Monster::new(MonsterBreed::CaveCrawler, "Cave crawler".into(), at, came);
        m.size = 5;
        m.power = 200;
        m.hide = 1;
        m
    }

    /// The body a lore megabeast has when it comes, for a page that tells
    /// of one not on the map.
    pub fn of_lore(seed: u64, beast: u16, title: String, kind: BeastKind) -> Monster {
        Monster::megabeast(seed, beast, title, kind, Pos::new(0, 0, 0), 0)
    }

    fn megabeast(
        seed: u64,
        beast: u16,
        title: String,
        kind: BeastKind,
        at: Pos,
        came: u64,
    ) -> Monster {
        let menace = i32::from(kind.def().menace);
        let mut m = Monster::new(MonsterBreed::Megabeast(beast), title, at, came);
        m.size = (menace * 3) as u8;
        m.power = BEAST_POWER + menace * BEAST_POWER_PER_MENACE;
        m.hide = menace / 3;
        m.limbs = match kind {
            BeastKind::Hydra | BeastKind::Titan | BeastKind::Demon => 4,
            _ => 2,
        };
        m.attacks = match kind {
            BeastKind::Wyrm | BeastKind::Titan | BeastKind::Demon => {
                vec![MonsterAttack::Bite, MonsterAttack::Fire]
            }
            BeastKind::Hydra => vec![MonsterAttack::Bite, MonsterAttack::Poison],
            BeastKind::Giant | BeastKind::Roc => vec![MonsterAttack::Bite],
        };
        let stuff = stuff_of(seed, Source::Lore(beast, kind));
        m.made_of(stuff);
        // The demons history raised are as strong as one dug up.
        if kind == BeastKind::Demon {
            m.size = demon_size(stuff);
            m.power = DEMON_POWER;
        }
        m
    }

    /// Fits the body to what it is made of: a mythical stuff sets the
    /// cover, a living one only adds to it; hit points and the strength
    /// of its blows scale, and the stuff may bring an attack.
    fn made_of(&mut self, stuff: Stuff) {
        let d = stuff.def();
        self.hide = if d.mythical {
            d.cover
        } else {
            (self.hide + d.cover).max(0)
        };
        let most = 4 * i32::from(BEAST_PART);
        self.size = (i32::from(self.size) * d.hp / 100).clamp(3, most) as u8;
        self.power = self.power * d.power / 100;
        if let Some(a) = d.attack
            && !self.attacks.contains(&a)
        {
            self.attacks.push(a);
        }
    }

    /// A seeded body: limbs, hide and one or two special attacks.
    fn forgotten(seed: u64, rng: &mut Rng, at: Pos, came: u64) -> Monster {
        let name = format!("{}, forgotten beast", made_up_name(rng));
        let mut m = Monster::new(MonsterBreed::Forgotten, name, at, came);
        m.limbs = rng.range_i32(2, 7) as u8;
        m.hide = rng.range_i32(1, 5);
        m.size = rng.range_i32(12, 25) as u8;
        m.power = rng.range_i32(250, 451);
        let first = if rng.chance(0.5) {
            MonsterAttack::Fire
        } else {
            MonsterAttack::Poison
        };
        m.attacks.push(first);
        if rng.chance(0.5) {
            m.attacks.push(if first == MonsterAttack::Fire {
                MonsterAttack::Poison
            } else {
                MonsterAttack::Fire
            });
        }
        m.made_of(stuff_of(seed, Source::Forgotten(&m.name.clone())));
        m
    }

    fn demon(seed: u64, rng: &mut Rng, at: Pos, came: u64) -> Monster {
        let name = format!("{} of the deep", made_up_name(rng));
        let stuff = stuff_of(seed, Source::Demon(&name));
        Monster::demon_of(name, stuff, at, came)
    }

    fn demon_of(name: String, stuff: Stuff, at: Pos, came: u64) -> Monster {
        let mut m = Monster::new(MonsterBreed::Demon, name, at, came);
        m.hide = 5;
        m.limbs = 4;
        m.attacks = vec![MonsterAttack::Bite];
        m.made_of(stuff);
        // A demon's strength is its own, whatever it is made of.
        m.size = demon_size(stuff);
        m.power = DEMON_POWER;
        m
    }

    pub(super) fn hunter(&self) -> Hunter {
        match self.breed {
            MonsterBreed::Demon => Hunter::Demon,
            MonsterBreed::CaveSpider | MonsterBreed::CaveCrawler => Hunter::Fauna(self.lair),
            MonsterBreed::Megabeast(_) | MonsterBreed::Forgotten => Hunter::Great,
        }
    }

    pub(super) fn dead(&self) -> bool {
        self.body.harm() >= self.size
    }

    /// Anything but cavern fauna.
    pub(super) fn great(&self) -> bool {
        !self.breed.is_fauna()
    }
}

// How strong demons and great beasts are. After a change, run the table:
// cargo test -p sim --lib -- --ignored --nocapture world::blows::duels::foes --exact

/// Strength of a demon's blows.
const DEMON_POWER: i32 = 700;

/// Points of injury that kill a demon. At most four full parts, 40.
const fn demon_size(stuff: Stuff) -> u8 {
    match stuff {
        Stuff::Mist | Stuff::Smoke => 34,
        Stuff::Blood | Stuff::Fire => 33,
        _ => 38,
    }
}

const BEAST_POWER: i32 = 200;
const BEAST_POWER_PER_MENACE: i32 = 80;

fn made_up_name(rng: &mut Rng) -> String {
    let mut name = String::new();
    for _ in 0..rng.range_i32(2, 4) {
        name += SYLLABLES[rng.range_i32(0, SYLLABLES.len() as i32) as usize];
    }
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Monsters {
    pub list: Vec<Monster>,
    next_id: u32,
    /// The deep realm has been broken into, and its demon came.
    pub deep_broken: bool,
    /// The world-year a forgotten beast last woke.
    forgotten_year: Option<i32>,
    /// Threats woken or freed in the colony's first year, held until it
    /// is out.
    held: Vec<Held>,
}

/// A monster event put off by the first year's grace.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Held {
    Fauna(u8, Pos),
    Forgotten,
    Beast(u16),
    Demon(Pos),
}

impl Monsters {
    /// A great monster is on the map.
    pub(super) fn great_here(&self) -> bool {
        self.list.iter().any(Monster::great)
    }

    pub(super) fn hash_into(&self, h: &mut super::Fnv) {
        h.write(self.list.len() as u64);
        for m in &self.list {
            h.write(u64::from(m.id));
            h.pos(m.pos);
            h.pos(m.lair);
            h.write(m.body.hash_word());
            h.write(u64::from(m.size));
            h.write(m.path.len() as u64);
            h.write(u64::from(m.move_cooldown));
            h.write(m.came);
        }
        h.write(u64::from(self.next_id));
        h.write(u64::from(self.deep_broken));
        h.write(self.forgotten_year.map_or(0, |y| 1 + y as u64));
        h.write(self.held.len() as u64);
    }
}

pub(super) fn part_word(part: BodyPart) -> &'static str {
    match part {
        BodyPart::Head => "head",
        BodyPart::Torso => "torso",
        BodyPart::Arm => "arm",
        BodyPart::Leg => "leg",
    }
}

impl World {
    pub fn monsters(&self) -> &[Monster] {
        &self.monsters.list
    }

    /// The strength of one of its blows: fire breath scales with the stuff.
    fn blow_power(&self, m: &Monster, attack: MonsterAttack) -> i32 {
        if attack == MonsterAttack::Fire {
            m.power * self.monster_stuff(m).def().fire / 100
        } else {
            m.power
        }
    }

    /// What its body is to a weapon.
    pub(super) fn monster_kit(&self, m: &Monster) -> Kit {
        let stuff = self.monster_stuff(m).def();
        Kit::stuff(m.hide, stuff.edge, stuff.blunt)
    }

    fn has_fists(&self, m: &Monster) -> bool {
        let beasts = &self.people.lore.beasts;
        matches!(m.breed, MonsterBreed::Megabeast(b)
            if beasts.get(usize::from(b)).is_some_and(|l| l.kind.has_fists()))
    }

    /// What a monster is made of: flesh for cavern fauna.
    pub fn monster_stuff(&self, m: &Monster) -> Stuff {
        let seed = self.world_map.history_seed;
        match m.breed {
            MonsterBreed::Megabeast(b) => self
                .people
                .lore
                .beasts
                .get(usize::from(b))
                .map_or(Stuff::Flesh, |l| stuff_of(seed, Source::Lore(b, l.kind))),
            MonsterBreed::Forgotten => stuff_of(seed, Source::Forgotten(&m.name)),
            MonsterBreed::Demon => stuff_of(seed, Source::Demon(&m.name)),
            _ => Stuff::Flesh,
        }
    }

    /// Whether the deep realm has been broken into.
    pub fn deep_broken(&self) -> bool {
        self.monsters.deep_broken
    }

    pub(super) fn add_monster(&mut self, mut m: Monster) {
        m.id = self.monsters.next_id;
        self.monsters.next_id += 1;
        self.saw_monster(&m);
        self.monsters.list.push(m);
    }

    /// Stands a megabeast on the map at `at`, for tests of what lists the
    /// units. Returns its id.
    pub fn put_beast_for_tests(&mut self, at: Pos) -> u32 {
        let lore = &mut self.people.lore.beasts;
        lore.push(crate::beast::Megabeast {
            name: "Test".to_string(),
            kind: BeastKind::Giant,
            lair: (at.x as u32, at.y as u32),
            woke: self.people.year,
            kills: 0,
            slain: None,
            layer: 0,
            freed: None,
        });
        let beast = (lore.len() - 1) as u16;
        let m = Monster::megabeast(
            self.world_map.history_seed,
            beast,
            "Test".to_string(),
            BeastKind::Giant,
            at,
            self.tick,
        );
        self.add_monster(m);
        self.monsters.next_id - 1
    }

    // ---- arrivals ----

    /// A megabeast stood at `at`, for tests of what the colony does at its coming.
    #[cfg(test)]
    pub(super) fn place_beast(&mut self, at: Pos) {
        let lore = &mut self.people.lore.beasts;
        lore.push(crate::beast::Megabeast {
            name: "Test".to_string(),
            kind: BeastKind::Giant,
            lair: (at.x as u32, at.y as u32),
            woke: self.people.year,
            kills: 0,
            slain: None,
            layer: 0,
            freed: None,
        });
        let beast = (lore.len() - 1) as u16;
        let m = Monster::megabeast(
            self.world_map.history_seed,
            beast,
            "Test".to_string(),
            BeastKind::Giant,
            at,
            self.tick,
        );
        self.add_monster(m);
    }

    /// The demon that comes up from the deep, made of `stuff`, for the
    /// fight tables.
    #[cfg(test)]
    pub(super) fn place_true_demon(&mut self, stuff: Stuff, at: Pos) {
        let seed = self.world_map.history_seed;
        let name = (0..)
            .map(|n| format!("Test {n} of the deep"))
            .find(|n| stuff_of(seed, Source::Demon(n)) == stuff)
            .expect("one of them is");
        self.add_monster(Monster::demon_of(name, stuff, at, self.tick));
    }

    /// A megabeast of `kind` stood at `at`, for the fight tables.
    #[cfg(test)]
    pub(super) fn place_megabeast(&mut self, kind: BeastKind, at: Pos) {
        let lore = &mut self.people.lore.beasts;
        lore.push(crate::beast::Megabeast {
            name: "Test".to_string(),
            kind,
            lair: (at.x as u32, at.y as u32),
            woke: self.people.year,
            kills: 0,
            slain: None,
            layer: 0,
            freed: None,
        });
        let beast = (lore.len() - 1) as u16;
        let seed = self.world_map.history_seed;
        let m = Monster::megabeast(seed, beast, "Test".to_string(), kind, at, self.tick);
        self.add_monster(m);
    }

    /// A demon made of `stuff` stood at `at`, for tests of what hurts it.
    #[cfg(test)]
    pub(super) fn place_demon_of(&mut self, stuff: Stuff, at: Pos) {
        let seed = self.world_map.history_seed;
        let name = (0..)
            .map(|n| format!("Test {n} of the deep"))
            .find(|n| stuff_of(seed, Source::Demon(n)) == stuff)
            .expect("one of them is");
        let mut m = Monster::new(MonsterBreed::Demon, name, at, self.tick);
        m.made_of(stuff);
        self.add_monster(m);
    }

    /// A cavern layer was opened for the first time: fauna wake, and now
    /// and then a forgotten beast.
    pub(super) fn cavern_opened(&mut self, layer: usize, at: Pos) {
        if self.in_grace_year() {
            self.monsters.held.push(Held::Fauna(layer as u8, at));
            self.monsters.held.push(Held::Forgotten);
        } else {
            self.wake_fauna(layer, at);
            self.wake_forgotten_beast();
        }
        self.free_bound_beasts(layer);
    }

    /// The colony's first year is out: what it held back now comes.
    fn release_held(&mut self) {
        for held in std::mem::take(&mut self.monsters.held) {
            match held {
                Held::Fauna(layer, at) => self.wake_fauna(usize::from(layer), at),
                Held::Forgotten => self.wake_forgotten_beast(),
                Held::Beast(beast) => self.beast_comes_or_waits(beast),
                Held::Demon(at) => self.wake_demon(at),
            }
        }
    }

    /// Digging down to cavern `layer` lets out the nearest bound megabeast
    /// in reach of the site, and it comes at once.
    fn free_bound_beasts(&mut self, layer: usize) {
        let year = self.people.year;
        let site = self.world_map.site;
        let freed = beast_freed_at(&self.people.lore.beasts, layer, site);
        if let Some(beast) = freed {
            self.people.lore.beasts[usize::from(beast)].freed = Some(year);
            self.chronicle(Happened::BeastFreed { beast });
            self.beast_comes_or_waits(beast);
        }
    }

    /// The megabeast `beast` comes to the colony from its lair, if the
    /// director allows. Whether the director held it back.
    fn beast_comes(&mut self, beast: u16) -> bool {
        if self.in_grace_year() {
            self.hold_beast(beast);
            return false;
        }
        let b = &self.people.lore.beasts[usize::from(beast)];
        let (kind, lair) = (b.kind, b.lair);
        let Some(at) = self.entry(lair) else {
            return false;
        };
        let spend = Spend::Beast(kind.def().menace);
        if !self.director_allows(spend, None) {
            return true;
        }
        self.director_spend(spend, None);
        self.beast_arrives(beast, at);
        false
    }

    pub(super) fn beast_arrives(&mut self, beast: u16, at: Pos) {
        let b = &self.people.lore.beasts[usize::from(beast)];
        let (title, kind) = (b.title(), b.kind);
        let seed = self.world_map.history_seed;
        self.add_monster(Monster::megabeast(seed, beast, title, kind, at, self.tick));
        self.events.push(Event::BeastComes { at });
    }

    /// The woken beast a debug call brings: one in reach of the colony if
    /// any is, and the ground it walks in on.
    pub(super) fn beast_to_call(&self) -> Option<(u16, Pos)> {
        let site = self.world_map.site;
        let mut loose: Vec<(bool, u16, (u32, u32))> = self
            .people
            .lore
            .beasts
            .iter()
            .enumerate()
            .filter(|(_, b)| b.slain.is_none() && b.loose())
            .map(|(i, b)| (cells_apart(b.lair, site) > BEAST_REACH, i as u16, b.lair))
            .collect();
        loose.sort_unstable();
        loose
            .into_iter()
            .find_map(|(_, i, lair)| Some((i, self.entry(lair)?)))
    }

    /// A freed or held beast the director turns away waits for the
    /// budget, not dropped like a missed daily roll.
    fn beast_comes_or_waits(&mut self, beast: u16) {
        if self.beast_comes(beast) {
            self.hold_beast(beast);
        }
    }

    fn hold_beast(&mut self, beast: u16) {
        let held = Held::Beast(beast);
        if !self.monsters.held.contains(&held) {
            self.monsters.held.push(held);
        }
    }

    /// One to three small creatures on the cavern floor around `at`.
    fn wake_fauna(&mut self, layer: usize, at: Pos) {
        let floor = material::CAVERN_FLOORS[layer];
        let mut spots = Vec::new();
        for dz in [0, 1, -1] {
            for dy in -16..=16 {
                for dx in -16..=16 {
                    let p = at.offset(dx, dy, dz);
                    let far = dx.abs().max(dy.abs()) >= 3;
                    if far
                        && self.map.get(p).is_some_and(|t| t.material() == floor)
                        && self.map.walkable(p)
                    {
                        spots.push(p);
                    }
                }
            }
            if !spots.is_empty() {
                break;
            }
        }
        let mut rng = Rng::mixed(self.tick ^ FAUNA_SALT ^ layer as u64);
        for _ in 0..rng.range_i32(1, 4) {
            if spots.is_empty() {
                break;
            }
            let p = spots.swap_remove(rng.range_i32(0, spots.len() as i32) as usize);
            let m = if rng.chance(0.5) {
                Monster::cave_spider(p, self.tick)
            } else {
                Monster::cave_crawler(p, self.tick)
            };
            self.add_monster(m);
        }
    }

    /// At most once a world-year, with no other great monster about, a
    /// forgotten beast wakes on the floor of the deepest cavern opened.
    fn wake_forgotten_beast(&mut self) {
        let year = self.people.year;
        if self.monsters.great_here() || self.monsters.forgotten_year == Some(year) {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ FORGOTTEN_SALT);
        if !rng.chance(FORGOTTEN_ODDS) {
            return;
        }
        let Some(deepest) = (0..self.caverns_found.len())
            .rev()
            .find(|&l| self.caverns_found[l])
        else {
            return;
        };
        let floor = material::CAVERN_FLOORS[deepest];
        let spots: Vec<Pos> = (0..self.map.tiles().len())
            .filter(|&i| self.map.tiles()[i].material() == floor)
            .map(|i| self.map.pos_of(i))
            .filter(|&p| self.map.walkable(p))
            .collect();
        if spots.is_empty() {
            return;
        }
        let at = spots[rng.range_i32(0, spots.len() as i32) as usize];
        self.monsters.forgotten_year = Some(year);
        let m = Monster::forgotten(self.world_map.history_seed, &mut rng, at, self.tick);
        self.add_monster(m);
        self.events.push(Event::ForgottenBeast { at });
    }

    /// A dig that reaches the sea over the deep realm lets its demon up,
    /// once in a world.
    pub(super) fn note_deep(&mut self, at: Pos) {
        if self.monsters.deep_broken
            || self
                .monsters
                .held
                .iter()
                .any(|h| matches!(h, Held::Demon(_)))
            || at.z > DEEP_LEVELS
            || self
                .map
                .get(Pos::new(at.x, at.y, 0))
                .is_none_or(|t| t.material() != material::DEEP_ROCK)
        {
            return;
        }
        if self.in_grace_year() {
            self.monsters.held.push(Held::Demon(at));
        } else {
            self.wake_demon(at);
        }
    }

    /// Whether the demon of the deep may still come.
    pub(super) fn demon_sleeps(&self) -> bool {
        !self.monsters.deep_broken
            && !self
                .monsters
                .held
                .iter()
                .any(|h| matches!(h, Held::Demon(_)))
    }

    /// Open ground in the deep over the sleeping demon's realm.
    pub(super) fn deep_ground(&self) -> Option<Pos> {
        let (sx, sy, sz) = self.map.size();
        (0..=DEEP_LEVELS.min(sz - 1))
            .flat_map(|z| (0..sy).flat_map(move |y| (0..sx).map(move |x| Pos::new(x, y, z))))
            .find(|&p| {
                self.map.walkable(p)
                    && self
                        .map
                        .get(Pos::new(p.x, p.y, 0))
                        .is_some_and(|t| t.material() == material::DEEP_ROCK)
            })
    }

    pub(super) fn wake_demon(&mut self, at: Pos) {
        self.monsters.deep_broken = true;
        let mut rng = Rng::mixed(self.tick ^ DEEP_SALT);
        let m = Monster::demon(self.world_map.history_seed, &mut rng, at, self.tick);
        self.add_monster(m);
        self.events.push(Event::DeepStirs { at });
    }

    /// Once a day: a megabeast that has stayed long enough goes home, and
    /// a woken one in reach of the colony may come.
    pub(super) fn monsters_day(&mut self) {
        let tick = self.tick;
        self.monsters.list.retain(|m| {
            !matches!(m.breed, MonsterBreed::Megabeast(_)) || tick < m.came + STAY_DAYS * DAY_TICKS
        });
        if self.in_grace_year() {
            return;
        }
        self.release_held();
        if self.citizens.is_empty() || self.monsters.great_here() {
            return;
        }
        let site = self.world_map.site;
        let lure = if self.colony_holds_artifact() {
            ARTIFACT_LURE
        } else {
            1.0
        };
        let mut rng = Rng::mixed(self.tick ^ ARRIVE_SALT);
        let coming = self
            .people
            .lore
            .beasts
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.slain.is_none() && b.loose() && cells_apart(b.lair, site) <= BEAST_REACH
            })
            .find(|(_, b)| rng.chance(ARRIVE_ODDS * lure * f32::from(b.kind.def().menace) / 10.0))
            .map(|(i, _)| i as u16);
        if let Some(beast) = coming {
            self.beast_comes(beast);
        }
    }

    fn colony_holds_artifact(&self) -> bool {
        self.people.lore.artifacts.iter().any(|a| {
            matches!(a.holder, Holder::Person(p)
                if self.people.get(p).allegiance == Allegiance::Colony)
        })
    }

    // ---- a tick of fighting ----

    pub(super) fn monsters_tick(&mut self) {
        if self.monsters.list.is_empty() {
            return;
        }
        let fighters = self.citizens_meet_monsters();
        let about = self.quarry_about();
        self.monsters_think(&about);
        self.monsters_trade_blows(&about, &fighters);
        self.monsters_move();
        self.spring_traps();
        self.bury_monsters(Monster::dead);
    }

    /// Whether a citizen at `at` sees a monster at `p`.
    pub(super) fn sees(&self, at: Pos, p: Pos) -> bool {
        near(at, p) && self.clear_line(at, p, SIGHT)
    }

    /// Citizens with a monster in sight fight or run. Returns those who
    /// fight.
    pub(super) fn citizens_meet_monsters(&mut self) -> Vec<CitizenId> {
        let ranks = self.squad_ranks();
        let foes: Vec<(Pos, u8)> = self.monsters.list.iter().map(|m| (m.pos, m.size)).collect();
        let defenders: Vec<Pos> = self
            .citizens
            .iter()
            .filter(|&(id, _)| self.can_fight(id) || ranks.contains_key(&id))
            .map(|(_, c)| c.pos)
            .collect();
        let mut fighting = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let at = self.citizens.get(cid).expect("live").pos;
            let close: Vec<(Pos, u8)> = foes
                .iter()
                .copied()
                .filter(|&(p, _)| self.sees(at, p))
                .collect();
            if close.is_empty() || self.stage_of(cid) == LifeStage::Baby {
                continue;
            }
            let squad = ranks.contains_key(&cid);
            let down = squad && self.stands_down(cid);
            let able = if squad {
                self.squad_can_fight(cid)
            } else {
                self.can_fight(cid)
                    && self.citizens.get(cid).expect("live").body.harm() < LIGHT_WOUND
            };
            let friends = defenders.iter().filter(|&&p| near(at, p)).count();
            let threat: usize = close.iter().map(|&(_, s)| usize::from(s) / 6 + 1).sum();
            let fights = able
                && !down
                && (squad || friends >= threat || self.alert.level == AlertLevel::Fight);
            if self.citizens.get(cid).expect("live").played {
                if able {
                    fighting.push(cid);
                }
                continue;
            }
            if (!fights && self.holds_still(cid, able))
                || self.citizens.get(cid).expect("live").perch.is_some()
            {
                continue;
            }
            let c = self.citizens.get(cid).expect("live");
            if !c.idle() || c.errand.is_some() {
                self.abandon(cid);
            }
            let spots: Vec<Pos> = close.iter().map(|&(p, _)| p).collect();
            if fights {
                fighting.push(cid);
                self.close_in_on(cid, &spots);
            } else {
                self.run_from(cid, &spots);
            }
        }
        fighting
    }

    /// Citizens and a giant that fights (an aggressive one, or any that
    /// was hurt): they stand and strike it when enough able friends are
    /// near or the alert says Fight, else they run, as from a monster.
    /// Hunters already after it keep to their hunt.
    pub(super) fn giants_tick(&mut self) {
        // fight() and monsters_tick() spring traps only while raiders or
        // monsters are on the map.
        if self.raiders.is_empty() && self.monsters.list.is_empty() {
            self.spring_traps();
        }
        let giants: Vec<(AnimalId, Pos, u8)> = self
            .animals
            .iter()
            .filter(|(_, a)| a.fights())
            .filter_map(|(id, a)| a.species.giant().map(|g| (id, a.pos, g.size)))
            .collect();
        if giants.is_empty() {
            return;
        }
        let fighters = self.citizens_meet_giants(&giants);
        self.strike_giants(&giants, &fighters);
        self.raiders_strike_giants();
    }

    /// Whether a wild giant that fights is in sight of `at`.
    pub(super) fn giant_near(&self, at: Pos) -> bool {
        self.animals
            .iter()
            .any(|(_, a)| a.fights() && near(at, a.pos))
    }

    pub(super) fn citizens_meet_giants(
        &mut self,
        giants: &[(AnimalId, Pos, u8)],
    ) -> Vec<CitizenId> {
        let ranks = self.squad_ranks();
        let defenders: Vec<Pos> = self
            .citizens
            .iter()
            .filter(|&(id, _)| self.can_fight(id) || ranks.contains_key(&id))
            .map(|(_, c)| c.pos)
            .collect();
        let mut fighting = Vec::new();
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            let c = self.citizens.get(cid).expect("live");
            let at = c.pos;
            let close: Vec<(AnimalId, Pos, u8)> = giants
                .iter()
                .copied()
                .filter(|&(_, p, _)| self.sees(at, p))
                .collect();
            if close.is_empty() || self.stage_of(cid) == LifeStage::Baby {
                continue;
            }
            if c.hunt
                .is_some_and(|h| close.iter().any(|&(id, _, _)| id == h.animal))
            {
                continue;
            }
            let squad = ranks.contains_key(&cid);
            let down = squad && self.stands_down(cid);
            let able = if squad {
                self.squad_can_fight(cid)
            } else {
                self.can_fight(cid) && c.body.harm() < LIGHT_WOUND
            };
            let friends = defenders.iter().filter(|&&p| near(at, p)).count();
            let threat: usize = close.iter().map(|&(_, _, s)| usize::from(s) / 2 + 1).sum();
            let fights = able
                && !down
                && (squad || friends >= threat || self.alert.level == AlertLevel::Fight);
            if self.citizens.get(cid).expect("live").played {
                if able {
                    fighting.push(cid);
                }
                continue;
            }
            if (!fights && self.holds_still(cid, able))
                || self.citizens.get(cid).expect("live").perch.is_some()
            {
                continue;
            }
            let c = self.citizens.get(cid).expect("live");
            if !c.idle() || c.errand.is_some() {
                self.abandon(cid);
            }
            let spots: Vec<Pos> = close.iter().map(|&(_, p, _)| p).collect();
            if fights {
                fighting.push(cid);
                self.close_in_on(cid, &spots);
            } else {
                self.run_from(cid, &spots);
            }
        }
        fighting
    }

    /// Each fighter beside a giant, or with a bow in line of it, strikes on
    /// their own beat; a blow that hurts is a wound to it.
    fn strike_giants(&mut self, giants: &[(AnimalId, Pos, u8)], fighters: &[CitizenId]) {
        let mut rng = Rng::mixed(self.tick ^ GIANT_BLOW_SALT);
        for &cid in fighters {
            if !(self.tick + u64::from(cid.index())).is_multiple_of(STRIKE_TICKS) {
                continue;
            }
            let at = self.citizens.get(cid).expect("live").pos;
            let kit = self.citizen_kit(cid);
            let shot = kit.shoots();
            let target = giants.iter().find(|&&(id, p, _)| {
                self.animals.get(id).is_some()
                    && if shot {
                        self.clear_line(at, p, super::BOW_RANGE)
                    } else {
                        beside(&self.map, at, p)
                    }
            });
            let Some(&(id, _, size)) = target else {
                continue;
            };
            let name = self.animals.get(id).expect("checked").species.name();
            let result = resolve(
                &mut rng,
                self.citizen_stats(cid),
                &kit,
                &Kit::hide(i32::from(size)),
            );
            let who = self.fighter_name(Who::Citizen(cid));
            self.log_combat(match result {
                Outcome::Miss => format!("{who} misses the {name}"),
                Outcome::Glance(part) if kit.blow() != Blow::Crush => format!(
                    "{who} strikes the {name}'s {} but the {} glances off",
                    part_word(part),
                    striking_word(&kit)
                ),
                Outcome::Glance(part) => {
                    format!(
                        "{who} strikes the {name}'s {} but the hide holds",
                        part_word(part)
                    )
                }
                Outcome::Hurt(part, _, _) => {
                    format!("{who} strikes the {name}'s {}", part_word(part))
                }
            });
            if let Some(c) = self.citizens.get_mut(cid) {
                c.skills.practice_fighting();
            }
            if matches!(result, Outcome::Hurt(..)) {
                self.wound_animal(id, cid);
            }
        }
    }

    /// A raider beside an aggressive giant strikes it on their own beat.
    fn raiders_strike_giants(&mut self) {
        let mut rng = Rng::mixed(self.tick ^ GIANT_BLOW_SALT.rotate_left(17));
        for index in 0..self.raiders.slot_count() {
            let Some(id) = self.raiders.id_at(index) else {
                continue;
            };
            if !(self.tick + u64::from(id.index())).is_multiple_of(STRIKE_TICKS) {
                continue;
            }
            let r = self.raiders.get(id).expect("live");
            let at = r.pos;
            if r.down() || !r.body.hands_free() || self.raider_hidden(r.band) {
                continue;
            }
            let target = self.animals.iter().find_map(|(aid, a)| {
                let g = a.species.giant()?;
                (g.temper == super::animals::Temper::Aggressive
                    && a.fights()
                    && beside(&self.map, at, a.pos))
                .then_some((aid, a.species.name(), g.size))
            });
            let Some((aid, name, size)) = target else {
                continue;
            };
            let kit = self.raider_kit(id);
            let result = resolve(&mut rng, Stats::RAIDER, &kit, &Kit::hide(i32::from(size)));
            let who = self.fighter_name(Who::Raider(id));
            if matches!(result, Outcome::Hurt(..)) {
                self.log_combat(format!("{who} strikes the {name}"));
                self.maul_animal(aid, &who);
            }
        }
    }

    /// Walks a fighting citizen to the nearest of `foes`.
    fn close_in_on(&mut self, cid: CitizenId, foes: &[Pos]) {
        let c = self.citizens.get_mut(cid).expect("live");
        let at = c.pos;
        if foes.iter().any(|&p| beside(&self.map, at, p)) {
            c.path.clear();
            return;
        }
        if !c.path.is_empty() && !(self.tick + u64::from(cid.index())).is_multiple_of(THINK) {
            return;
        }
        let mut path = std::mem::take(&mut c.path);
        self.search.best(&self.map, at, &mut path, 0, |p| {
            foes.contains(&p).then_some((0, ()))
        });
        // The path ends on the monster's tile: stop beside it.
        if !path.is_empty() {
            path.remove(0);
        }
        self.citizens.get_mut(cid).expect("live").path = path;
    }

    /// Each monster picks what it would most like to reach of all it
    /// hunts. All of them go only for those they can see, and fauna never
    /// far from where they woke; a great one with nothing in sight roams.
    pub(super) fn monsters_think(&mut self, about: &[Quarry]) {
        for i in 0..self.monsters.list.len() {
            let m = &self.monsters.list[i];
            if !(self.tick + u64::from(m.id)).is_multiple_of(THINK) {
                continue;
            }
            let (pos, fauna, m_id, hunter) = (m.pos, m.breed.is_fauna(), m.id, m.hunter());
            let wanted: Vec<(Pos, u8, bool)> = about
                .iter()
                .filter(|q| near(pos, q.pos) && self.hunts(hunter, **q) && self.sees(pos, q.pos))
                .map(|&q| {
                    let person = matches!(q.who, Prey::Citizen(_));
                    (q.pos, self.quarry_rank(pos, q), person)
                })
                .collect();
            let Some(soonest) = wanted.iter().map(|w| w.1).min() else {
                // Nothing in sight: roam on, and keep a walk already begun.
                if fauna {
                    self.monsters.list[i].path.clear();
                } else if self.monsters.list[i].path.is_empty() {
                    let mut rng = Rng::mixed(self.tick ^ WANDER_SALT ^ u64::from(m_id));
                    let path = self.roam_path(&mut rng, pos);
                    self.monsters.list[i].path = path;
                }
                continue;
            };
            if wanted
                .iter()
                .any(|&(p, r, _)| r == soonest && beside(&self.map, pos, p))
            {
                self.monsters.list[i].path.clear();
                continue;
            }
            let mut path = Vec::new();
            let found = self
                .search
                .best(&self.map, pos, &mut path, soonest, |p| {
                    let here = wanted.iter().filter(|w| w.0 == p);
                    here.map(|w| w.1).min().map(|r| (r, ()))
                })
                .is_some();
            // A beast that can reach no one and none of what it sees roams
            // on rather than standing by a pen.
            if !found && !fauna && !wanted.iter().any(|w| w.2) {
                if self.monsters.list[i].path.is_empty() {
                    let mut rng = Rng::mixed(self.tick ^ WANDER_SALT ^ u64::from(m_id));
                    self.monsters.list[i].path = self.roam_path(&mut rng, pos);
                }
                continue;
            }
            if found && !path.is_empty() {
                path.remove(0);
            }
            self.monsters.list[i].path = path;
        }
    }

    /// A few steps one way from `at`, turning when blocked, in reverse
    /// order as a path is kept.
    fn roam_path(&self, rng: &mut Rng, at: Pos) -> Vec<Pos> {
        let steps = rng.range_i32(ROAM.0, ROAM.1) as usize;
        let mut dir = DIRECTIONS[rng.range_i32(0, 8) as usize];
        let (mut at, mut turns) = (at, 0);
        let mut path = Vec::new();
        while path.len() < steps && turns < 3 {
            if let Some(next) = step_toward(&self.map, at, dir) {
                path.push(next);
                at = next;
            } else {
                dir = DIRECTIONS[rng.range_i32(0, 8) as usize];
                turns += 1;
            }
        }
        path.reverse();
        path
    }

    /// Everyone beside a monster may land a blow on their own beat, and
    /// each monster strikes with every limb, at people before animals.
    pub(super) fn monsters_trade_blows(&mut self, about: &[Quarry], fighters: &[CitizenId]) {
        let mut rng = Rng::mixed(self.tick ^ BLOW_SALT);
        for i in 0..self.monsters.list.len() {
            let m = &self.monsters.list[i];
            if !(self.tick + u64::from(m.id)).is_multiple_of(STRIKE_TICKS) || m.dead() {
                continue;
            }
            let (pos, limbs, name, hunter) = (m.pos, m.limbs, m.name.clone(), m.hunter());
            let fists = self.has_fists(m);
            let beat = (self.tick / STRIKE_TICKS) as usize;
            let attack = m.attacks[beat % m.attacks.len()];
            let power = self.blow_power(m, attack);
            let stats = Stats {
                level: 0,
                agility: 10,
                power,
            };
            let killer = Killer {
                name: name.clone(),
                cause: match m.breed {
                    MonsterBreed::Megabeast(beast) => DeathCause::Beast { beast },
                    MonsterBreed::Demon => DeathCause::Demons,
                    _ => DeathCause::Raiding,
                },
                beast: match m.breed {
                    MonsterBreed::Megabeast(beast) => Some(beast),
                    _ => None,
                },
                threat: usize::from(m.size) / 6 + 1,
            };
            let victims: Vec<Quarry> = about
                .iter()
                .copied()
                .filter(|q| beside(&self.map, pos, q.pos) && self.hunts(hunter, *q))
                .take(usize::from(limbs))
                .collect();
            for victim in victims {
                let at = victim.pos;
                let wound_of = |points: u8| match attack {
                    MonsterAttack::Bite if fists => (Wound::Break, points),
                    MonsterAttack::Bite => (Wound::Cut, points),
                    MonsterAttack::Fire => (Wound::Burn, points),
                    MonsterAttack::Poison => (Wound::Cut, points.max(2)),
                };
                let (against, who) = match victim.who {
                    Prey::Citizen(cid) if self.citizens.get(cid).is_some() => {
                        (self.citizen_kit(cid), self.fighter_name(Who::Citizen(cid)))
                    }
                    Prey::Raider(id) if self.raiders.get(id).is_some() => {
                        (self.raider_kit(id), self.fighter_name(Who::Raider(id)))
                    }
                    Prey::Monster(id) => {
                        self.maul_monster(id, &name, stats, &mut rng);
                        continue;
                    }
                    Prey::Animal(id) => {
                        let Some(a) = self.animals.get(id) else {
                            continue;
                        };
                        let hide = a.species.giant().map_or(0, |g| i32::from(g.size));
                        let result = resolve(&mut rng, stats, &Kit::default(), &Kit::hide(hide));
                        if matches!(result, Outcome::Hurt(..)) {
                            if attack == MonsterAttack::Fire {
                                self.light_fire(Area::single(at), true);
                            }
                            if self.maul_animal(id, &name) {
                                self.monster_eats(i);
                            }
                        }
                        continue;
                    }
                    _ => continue,
                };
                let result = resolve(&mut rng, stats, &Kit::default(), &against);
                self.log_combat(match result {
                    Outcome::Miss => format!("{name} misses {who}"),
                    Outcome::Glance(part) => format!(
                        "{name} {} {who}'s {} but the armour holds",
                        attack.verb(fists),
                        part_word(part)
                    ),
                    Outcome::Hurt(part, _, _) => {
                        format!("{name} {} {who}'s {}", attack.verb(fists), part_word(part))
                    }
                });
                let Outcome::Hurt(part, _, points) = result else {
                    continue;
                };
                let (wound, points) = wound_of(points);
                if attack == MonsterAttack::Fire {
                    self.light_fire(Area::single(at), true);
                }
                match victim.who {
                    Prey::Citizen(cid) => {
                        if self.injure(cid, part, wound, points, Death::Slain)
                            && let Some(b) = killer.beast
                        {
                            self.people.lore.beasts[usize::from(b)].kills += 1;
                        }
                    }
                    Prey::Raider(id) => {
                        self.maul_raider(id, &killer, part, wound, points);
                    }
                    _ => {}
                }
            }
        }
        self.bury_the_beaten();
        self.raiders_strike_monsters(&mut rng);
        self.bury_the_beaten();
        for &cid in fighters {
            if !(self.tick + u64::from(cid.index())).is_multiple_of(STRIKE_TICKS) {
                continue;
            }
            // A monster may have killed them on this same beat.
            let Some(at) = self.citizens.get(cid).map(|c| c.pos) else {
                continue;
            };
            let kit = self.citizen_kit(cid);
            let shot = kit.shoots();
            let target = self.monsters.list.iter().position(|m| {
                if shot {
                    self.clear_line(at, m.pos, super::BOW_RANGE)
                } else {
                    beside(&self.map, at, m.pos)
                }
            });
            let Some(i) = target else {
                continue;
            };
            let m = &self.monsters.list[i];
            let stuff = self.monster_stuff(m).def();
            let (name, against) = (m.name.clone(), self.monster_kit(m));
            let result = resolve(&mut rng, self.citizen_stats(cid), &kit, &against);
            let who = self.fighter_name(Who::Citizen(cid));
            self.log_combat(match result {
                Outcome::Miss => format!("{who} misses {name}"),
                Outcome::Glance(part) if kit.blow() != Blow::Crush => format!(
                    "{who} strikes {name}'s {} but the {} glances off the {}",
                    part_word(part),
                    striking_word(&kit),
                    stuff.hide
                ),
                Outcome::Glance(part) => {
                    format!(
                        "{who} strikes {name}'s {} but {}",
                        part_word(part),
                        stuff.turned
                    )
                }
                Outcome::Hurt(part, Wound::Cut, _) if stuff.edge <= -30 => {
                    format!(
                        "{who} strikes {name}'s {}, though the {} scarcely bites the {}",
                        part_word(part),
                        striking_word(&kit),
                        stuff.name
                    )
                }
                Outcome::Hurt(part, _, _) => {
                    format!("{who} strikes {name}'s {}", part_word(part))
                }
            });
            if let Some(c) = self.citizens.get_mut(cid) {
                c.skills.practice_fighting();
            }
            self.saw_strike(cid, self.monsters.list[i].id);
            if let Outcome::Hurt(part, wound, points) = result {
                self.monsters.list[i].body.hurt_beast(part, wound, points);
                self.monster_bleeds(self.monsters.list[i].id, wound, points);
            }
        }
    }

    /// A raider with a monster beside them or in their bow's line strikes
    /// it on their own beat, unless a citizen is at their elbow.
    fn raiders_strike_monsters(&mut self, rng: &mut Rng) {
        for index in 0..self.raiders.slot_count() {
            let Some(id) = self.raiders.id_at(index) else {
                continue;
            };
            if !(self.tick + u64::from(id.index())).is_multiple_of(STRIKE_TICKS) {
                continue;
            }
            let r = self.raiders.get(id).expect("live");
            let at = r.pos;
            if r.down()
                || !r.body.hands_free()
                || self.raider_hidden(r.band)
                || self
                    .citizens
                    .iter()
                    .any(|(_, c)| beside(&self.map, at, c.pos))
            {
                continue;
            }
            let kit = self.raider_kit(id);
            let shot = kit.shoots();
            let target = self.monsters.list.iter().position(|m| {
                if shot {
                    self.clear_line(at, m.pos, super::BOW_RANGE)
                } else {
                    beside(&self.map, at, m.pos)
                }
            });
            let Some(i) = target else {
                continue;
            };
            let m = &self.monsters.list[i];
            let (name, against) = (m.name.clone(), self.monster_kit(m));
            let result = resolve(rng, Stats::RAIDER, &kit, &against);
            let who = self.fighter_name(Who::Raider(id));
            self.log_combat(match result {
                Outcome::Miss => format!("{who} misses {name}"),
                Outcome::Glance(part) => {
                    format!("{who} strikes {name}'s {} to no harm", part_word(part))
                }
                Outcome::Hurt(part, _, _) => format!("{who} strikes {name}'s {}", part_word(part)),
            });
            if shot && let Some(r) = self.raiders.get_mut(id) {
                r.ammo = r.ammo.saturating_sub(1);
            }
            if let Outcome::Hurt(part, wound, points) = result {
                self.monsters.list[i].body.hurt_beast(part, wound, points);
                self.monster_bleeds(self.monsters.list[i].id, wound, points);
            }
        }
    }

    fn monsters_move(&mut self) {
        for m in &mut self.monsters.list {
            let Some(&next) = m.path.last() else {
                continue;
            };
            let strayed = m.breed.is_fauna()
                && (next.z != m.lair.z || distance(next, m.lair) > LEASH * LEASH);
            if m.move_cooldown > 0 {
                m.move_cooldown -= 1;
            } else if !strayed && self.map.walkable(next) {
                let on_lift = super::carts::is_lift_step(&self.map, m.pos, next);
                m.pos = next;
                m.path.pop();
                m.move_cooldown = if on_lift {
                    LIFT_TICKS
                } else {
                    MOVE_TICKS - 1 + m.body.slowness()
                };
            } else {
                m.path.clear();
            }
        }
    }

    /// Removes the monsters that fell this tick to the colony.
    pub(super) fn bury_monsters(&mut self, felled: impl Fn(&Monster) -> bool) {
        self.bury(felled, true);
    }

    /// Removes the monsters another monster or a raider brought down,
    /// which is no deed of the colony's.
    fn bury_the_beaten(&mut self) {
        self.bury(Monster::dead, false);
    }

    fn bury(&mut self, felled: impl Fn(&Monster) -> bool, ours: bool) {
        let fallen: Vec<Monster> = self
            .monsters
            .list
            .iter()
            .filter(|m| felled(m))
            .cloned()
            .collect();
        self.monsters.list.retain(|m| !felled(m));
        for m in fallen {
            self.log_combat(format!("{} is slain", m.name));
            self.events.push(Event::MonsterSlain { at: m.pos });
            self.monster_pool(m.pos, self.monster_stuff(&m));
            self.leave_remains(&m);
            self.saw_monster_fall(&m);
            if let MonsterBreed::Megabeast(b) = m.breed {
                self.people.lore.beasts[usize::from(b)].slain = Some(self.people.year);
                if ours {
                    self.chronicle(Happened::BeastSlain { beast: b });
                    self.add_to_legend(crate::Feat::Beast);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{self, Z};
    use crate::{BodyPart, Command, Shape, Species, Tile, Wound, YEAR_TICKS};

    /// A hall with `n` citizens in a knot, the first the one to watch, and
    /// a foe of `size` in sight of them all.
    fn knot(n: i32) -> (World, Vec<CitizenId>) {
        let mut w = testkit::hall();
        let ids = (0..n).map(|i| testkit::citizen(&mut w, 3 + i, 3)).collect();
        (w, ids)
    }

    #[test]
    fn breaking_into_a_cavern_lets_out_only_the_nearest_bound_beast_in_reach() {
        let mut w = testkit::hall();
        let site = w.world_map.site;
        let bound = |dx: u32, kind| crate::beast::Megabeast {
            name: format!("Bound{dx}"),
            kind,
            lair: (site.0 + dx, site.1),
            woke: 5,
            kills: 0,
            slain: None,
            layer: 2,
            freed: None,
        };
        w.people.lore.beasts = vec![
            bound(9, BeastKind::Wyrm),
            bound(3, BeastKind::Giant),
            bound(BEAST_REACH + 1, BeastKind::Roc),
        ];
        w.free_bound_beasts(0);
        assert!(w.people.lore.beasts.iter().all(|b| b.freed.is_none()));
        w.free_bound_beasts(1);
        let freed: Vec<bool> = w
            .people
            .lore
            .beasts
            .iter()
            .map(|b| b.freed.is_some())
            .collect();
        assert_eq!(freed, [false, true, false]);
        assert_eq!(w.people.lore.beasts[1].freed, Some(w.people.year));
        w.free_bound_beasts(2);
        let freed: Vec<bool> = w
            .people
            .lore
            .beasts
            .iter()
            .map(|b| b.freed.is_some())
            .collect();
        assert_eq!(freed, [true, true, false], "the next dig frees the next");
    }

    /// Blows (a trained fighter with a steel sword) it takes to bring
    /// down a demon of `stuff` with the same base body.
    fn blows_to_slay(stuff: Stuff) -> u32 {
        let mut m = Monster::new(MonsterBreed::Demon, "Test".into(), Pos::new(0, 0, Z), 0);
        m.size = 36;
        m.hide = 5;
        m.made_of(stuff);
        let sword = [(
            crate::ItemKind::Sword,
            material::STEEL_BAR,
            crate::Quality::Plain,
        )];
        let kit = Kit::new(sword.into_iter(), 0);
        let against = {
            let d = stuff.def();
            Kit::stuff(m.hide, d.edge, d.blunt)
        };
        let by = Stats {
            level: 3,
            agility: 10,
            power: 100,
        };
        let mut rng = Rng::mixed(5);
        let mut blows = 0;
        while !m.dead() {
            blows += 1;
            assert!(
                blows < 20_000,
                "{stuff:?} never dies {} {:?}",
                m.size,
                m.body
            );
            if let Outcome::Hurt(part, wound, points) = resolve(&mut rng, by, &kit, &against) {
                m.body.hurt_beast(part, wound, points);
            }
        }
        blows
    }

    #[test]
    fn a_mist_demon_dies_to_fewer_blows_than_an_iron_one() {
        let (mist, iron) = (blows_to_slay(Stuff::Mist), blows_to_slay(Stuff::Iron));
        assert!(mist * 3 < iron, "mist {mist} blows, iron {iron}");
        assert!(blows_to_slay(Stuff::Smoke) < blows_to_slay(Stuff::Obsidian));
    }

    #[test]
    fn what_a_beast_is_made_of_sets_its_body_and_attacks() {
        let mut m = Monster::new(MonsterBreed::Demon, "Test".into(), Pos::new(0, 0, Z), 0);
        m.size = 40;
        m.hide = 5;
        m.power = 600;
        m.attacks = vec![MonsterAttack::Bite];
        m.made_of(Stuff::Mist);
        assert_eq!((m.size, m.hide, m.power), (14, 0, 720));
        assert_eq!(m.attacks, [MonsterAttack::Bite, MonsterAttack::Poison]);
        m.made_of(Stuff::Mist);
        assert_eq!(m.attacks.len(), 2, "no attack twice");
        let mut living = Monster::new(MonsterBreed::Megabeast(0), "Test".into(), m.pos, 0);
        living.hide = 2;
        living.size = 24;
        living.made_of(Stuff::Scale);
        assert_eq!((living.hide, living.size, living.power), (3, 24, 150));
        living.made_of(Stuff::Feather);
        living.made_of(Stuff::Feather);
        assert_eq!(living.hide, 1);
        let mut tiny = Monster::new(MonsterBreed::Demon, "T".into(), m.pos, 0);
        tiny.size = 4;
        tiny.made_of(Stuff::Mist);
        assert_eq!(tiny.size, 3, "never fewer than three hit points");
    }

    #[test]
    fn a_great_monster_made_in_a_world_is_made_of_its_derived_stuff() {
        let mut w = testkit::hall();
        w.place_beast(Pos::new(11, 3, Z));
        let m = w.monsters.list[0].clone();
        let stuff = w.monster_stuff(&m);
        assert_eq!(stuff, crate::stuff_of(0, Source::Lore(0, BeastKind::Giant)));
        assert!(!stuff.is_mythical());
        let mut rng = Rng::mixed(9);
        let d = Monster::demon(41, &mut rng, m.pos, 0);
        assert!(d.attacks.contains(&MonsterAttack::Bite));
        let s = stuff_of(41, Source::Demon(&d.name));
        assert!(s.is_mythical());
        assert_eq!(d.hide, s.def().cover);
        let f = Monster::forgotten(41, &mut Rng::mixed(9), m.pos, 0);
        let fs = stuff_of(41, Source::Forgotten(&f.name));
        let plain = Monster::forgotten(41, &mut Rng::mixed(9), m.pos, 0);
        assert_eq!(f, plain, "the same seed makes the same beast");
        if fs.is_mythical() {
            assert_eq!(f.hide, fs.def().cover);
        }
    }

    /// The combat log after a citizen (with `sword` or bare-handed) has
    /// fought a demon of `stuff` for a while.
    fn log_of_a_duel(stuff: Stuff, sword: bool) -> Vec<String> {
        let (mut w, ids) = knot(1);
        if sword {
            w.citizens.get_mut(ids[0]).unwrap().arms.worn = vec![crate::world::squads::Worn {
                kind: crate::ItemKind::Sword,
                material: material::IRON_BAR,
                quality: crate::Quality::Plain,
            }];
        }
        let seed = (0..)
            .find(|&s| stuff_of(s, Source::Demon("Test demon")) == stuff)
            .unwrap();
        w.world_map.history_seed = seed;
        let at = Pos::new(4, 3, Z);
        let mut m = Monster::new(MonsterBreed::Demon, "Test demon".into(), at, 0);
        m.size = 40;
        m.made_of(stuff);
        m.power = 0;
        w.add_monster(m);
        assert_eq!(w.monster_stuff(&w.monsters.list[0]), stuff);
        for _ in 0..400 {
            w.tick += 1;
            let about = w.quarry_about();
            w.monsters_trade_blows(&about, &ids);
        }
        w.combat_log().iter().cloned().collect()
    }

    #[test]
    fn the_combat_log_says_what_blows_do_to_a_body_of_mist_or_iron() {
        let mist = log_of_a_duel(Stuff::Mist, true);
        assert!(
            mist.iter()
                .any(|l| l.ends_with("though the sword scarcely bites the mist")),
            "{mist:?}"
        );
        let iron = log_of_a_duel(Stuff::Iron, false);
        assert!(
            iron.iter()
                .any(|l| l.ends_with("but the blow rings off the iron")),
            "{iron:?}"
        );
        let turned = log_of_a_duel(Stuff::Iron, true);
        assert!(
            turned.iter().all(|l| !l.starts_with("Someone strikes")
                || l.ends_with("but the sword glances off the plates of iron")),
            "a plain iron sword does nothing to iron: {turned:?}"
        );
        let gold = log_of_a_duel(Stuff::Gold, true);
        assert!(gold.iter().all(|l| !l.contains("scarcely")));
    }

    #[test]
    fn a_fire_beast_breathes_harder_and_no_body_outgrows_what_it_can_take() {
        let mut w = testkit::hall();
        let seed = (0..)
            .find(|&s| stuff_of(s, Source::Demon("Test demon")) == Stuff::Fire)
            .unwrap();
        w.world_map.history_seed = seed;
        let mut m = Monster::new(
            MonsterBreed::Demon,
            "Test demon".into(),
            Pos::new(4, 3, Z),
            0,
        );
        m.power = 600;
        assert_eq!(w.blow_power(&m, MonsterAttack::Fire), 900);
        assert_eq!(w.blow_power(&m, MonsterAttack::Bite), 600);
        m.size = 40;
        m.made_of(Stuff::Iron);
        assert_eq!(
            m.size, 40,
            "a body can take at most ten on each of four parts"
        );
    }

    fn beast(w: &mut World, size: u8) {
        w.place_beast(Pos::new(11, 3, Z));
        w.monsters.list[0].size = size;
    }

    fn giant(w: &mut World, size: u8) -> Vec<(AnimalId, Pos, u8)> {
        let at = Pos::new(11, 3, Z);
        w.spawn_animal(at, Species::DireWolf, false);
        let id = w.animals.iter().next().expect("the wolf").0;
        vec![(id, at, size)]
    }

    fn hold_at_off(w: &mut World, cid: CitizenId) {
        w.submit(Command::AddBurrow);
        w.apply_pending();
        w.alert.shelter = w.burrows.keys().next().copied();
        w.alert.held.insert(cid);
    }

    fn wound(w: &mut World, cid: CitizenId) {
        let body = &mut w.citizens.get_mut(cid).unwrap().body;
        for (part, n) in [
            (BodyPart::Torso, 5),
            (BodyPart::Head, 2),
            (BodyPart::Leg, 1),
        ] {
            body.hurt_part(part, Wound::Burn, n);
        }
    }

    /// A citizen on (3,3) and a beast on (4,4), with walls on the listed
    /// corner tiles; true when the beast hurt anyone over many beats.
    fn bites_across_corner(walls: &[(i32, i32)]) -> bool {
        let (mut w, ids) = knot(1);
        for &(x, y) in walls {
            w.map.set(
                Pos::new(x, y, Z),
                crate::Tile::new(crate::material::STONE, crate::Shape::Wall),
            );
        }
        w.place_beast(Pos::new(4, 4, Z));
        w.monsters.list[0].pos = Pos::new(4, 4, Z);
        let id = w.monsters.list[0].id;
        for _ in 0..600 {
            w.tick += 1;
            if (w.tick + u64::from(id)).is_multiple_of(STRIKE_TICKS) {
                let about = w.quarry_about();
                w.monsters_trade_blows(&about, &[]);
            }
        }
        w.citizens.get(ids[0]).is_none_or(|c| c.body.harm() > 0)
    }

    #[test]
    fn a_monster_does_not_bite_through_a_wall_corner() {
        assert!(bites_across_corner(&[]), "open corner: it bites");
        assert!(!bites_across_corner(&[(4, 3), (3, 4)]), "sealed corner");
        assert!(!bites_across_corner(&[(4, 3)]), "one side walled");
        assert!(!bites_across_corner(&[(3, 4)]), "other side walled");
    }

    #[test]
    fn melee_reach_matches_the_walking_rule() {
        let mut w = testkit::hall();
        let (a, d, side) = (Pos::new(3, 3, Z), Pos::new(4, 4, Z), Pos::new(4, 3, Z));
        assert!(beside(&w.map, a, d) && beside(&w.map, a, side));
        w.map.set(
            side,
            crate::Tile::new(crate::material::STONE, crate::Shape::Wall),
        );
        assert!(!beside(&w.map, a, d), "diagonal cuts the wall corner");
        assert!(beside(&w.map, a, Pos::new(3, 4, Z)), "orthogonal stays");
        assert!(!beside(&w.map, a, Pos::new(3, 3, Z + 1)), "other level");
        assert!(!beside(&w.map, a, Pos::new(5, 3, Z)), "two away");
    }

    #[test]
    fn a_placed_beast_is_counted_in_the_lore_when_it_kills_and_is_slain() {
        let (mut w, _) = knot(1);
        w.place_beast(Pos::new(4, 3, Z));
        assert_eq!(w.people.lore.beasts.len(), 1);
        let id = w.monsters.list[0].id;
        for _ in 0..2000 {
            if w.people.lore.beasts[0].kills > 0 {
                break;
            }
            w.tick += 1;
            if (w.tick + u64::from(id)).is_multiple_of(STRIKE_TICKS) {
                let about = w.quarry_about();
                w.monsters_trade_blows(&about, &[]);
            }
        }
        assert_eq!(w.people.lore.beasts[0].kills, 1, "it killed the citizen");
        assert_eq!(w.people.lore.beasts[0].slain, None);
        w.monsters.list[0].size = 1;
        w.monsters.list[0]
            .body
            .hurt_part(BodyPart::Torso, Wound::Cut, 5);
        w.bury_monsters(Monster::dead);
        assert!(w.monsters.list.is_empty());
        assert_eq!(w.people.lore.beasts[0].slain, Some(w.people.year));
    }

    #[test]
    fn citizens_stand_to_a_monster_when_friends_match_its_threat() {
        let (mut w, ids) = knot(3);
        beast(&mut w, 12);
        assert!(w.citizens_meet_monsters().contains(&ids[0]), "3 meet 3");
        let (mut w, ids) = knot(2);
        beast(&mut w, 12);
        assert!(!w.citizens_meet_monsters().contains(&ids[0]), "2 run");
        w.alert.level = AlertLevel::Fight;
        assert!(w.citizens_meet_monsters().contains(&ids[0]), "Fight stands");
    }

    #[test]
    fn a_squad_member_stands_to_a_monster_though_outnumbered() {
        let (mut w, ids) = knot(1);
        beast(&mut w, 12);
        assert!(!w.citizens_meet_monsters().contains(&ids[0]));
        w.add_squad();
        w.join_squad(0, ids[0]);
        assert!(w.citizens_meet_monsters().contains(&ids[0]));
    }

    #[test]
    fn citizens_stand_to_a_giant_when_friends_match_its_threat() {
        let (mut w, ids) = knot(4);
        let g = giant(&mut w, 6);
        assert!(w.citizens_meet_giants(&g).contains(&ids[0]), "4 meet 4");
        let (mut w, ids) = knot(3);
        let g = giant(&mut w, 6);
        assert!(!w.citizens_meet_giants(&g).contains(&ids[0]), "3 run");
        w.alert.level = AlertLevel::Fight;
        assert!(w.citizens_meet_giants(&g).contains(&ids[0]), "Fight stands");
    }

    #[test]
    fn a_squad_member_stands_to_a_giant_unless_held_at_level_off_or_hurt() {
        let (mut w, ids) = knot(1);
        let g = giant(&mut w, 6);
        w.add_squad();
        w.join_squad(0, ids[0]);
        assert!(w.citizens_meet_giants(&g).contains(&ids[0]), "free");
        hold_at_off(&mut w, ids[0]);
        assert!(!w.citizens_meet_giants(&g).contains(&ids[0]), "held at Off");
        w.alert.level = AlertLevel::Fight;
        assert!(w.citizens_meet_giants(&g).contains(&ids[0]), "Fight");
        wound(&mut w, ids[0]);
        assert!(!w.citizens_meet_giants(&g).contains(&ids[0]), "hurt");
    }

    #[test]
    fn a_held_civilian_still_stands_to_a_giant_with_friends_enough() {
        let (mut w, ids) = knot(4);
        let g = giant(&mut w, 6);
        hold_at_off(&mut w, ids[0]);
        assert!(w.citizens_meet_giants(&g).contains(&ids[0]));
    }

    #[test]
    fn a_hurt_citizen_does_not_stand_to_a_giant_even_with_friends_or_a_squad() {
        let (mut w, ids) = knot(4);
        let g = giant(&mut w, 6);
        wound(&mut w, ids[0]);
        assert!(!w.citizens_meet_giants(&g).contains(&ids[0]));
        w.add_squad();
        w.join_squad(0, ids[1]);
        wound(&mut w, ids[1]);
        assert!(!w.citizens_meet_giants(&g).contains(&ids[1]));
    }

    #[test]
    fn a_fighter_walks_toward_a_foe_and_stops_once_beside_it() {
        let (mut w, ids) = knot(1);
        let cid = ids[0];
        let foe = Pos::new(11, 3, Z);
        while !(w.tick + u64::from(cid.index())).is_multiple_of(THINK) {
            w.tick += 1;
        }
        w.close_in_on(cid, &[foe]);
        let path = w.citizens.get(cid).unwrap().path.clone();
        assert!(!path.is_empty(), "it sets off");
        assert!(!path.contains(&foe), "it stops short of the foe's tile");
        assert!(beside(&w.map, path[0], foe));
        w.citizens.get_mut(cid).unwrap().pos = Pos::new(10, 3, Z);
        w.close_in_on(cid, &[foe]);
        assert!(
            w.citizens.get(cid).unwrap().path.is_empty(),
            "beside: halts"
        );
    }

    #[test]
    fn a_fighter_keeps_its_path_between_thinking_beats() {
        let (mut w, ids) = knot(1);
        let cid = ids[0];
        while (w.tick + u64::from(cid.index())).is_multiple_of(THINK) {
            w.tick += 1;
        }
        let step = Pos::new(3, 4, Z);
        w.citizens.get_mut(cid).unwrap().path = vec![step];
        w.close_in_on(cid, &[Pos::new(11, 3, Z)]);
        assert_eq!(w.citizens.get(cid).unwrap().path, vec![step]);
    }

    /// Whether the beast's path ends beside the citizen on (3,3).
    fn heads_for_citizen(w: &World) -> bool {
        w.monsters.list[0]
            .path
            .first()
            .is_some_and(|&p| beside(&w.map, p, Pos::new(3, 3, Z)))
    }

    #[test]
    fn a_great_beast_hunts_only_citizens_it_can_see() {
        let (mut w, _) = knot(1);
        beast(&mut w, 30);
        w.monsters.list[0].pos = Pos::new(3 + SIGHT, 3, Z);
        w.tick = 0;
        let id = u64::from(w.monsters.list[0].id);
        while !(w.tick + id).is_multiple_of(THINK) {
            w.tick += 1;
        }
        let about = w.quarry_about();
        w.monsters_think(&about);
        assert!(!w.monsters.list[0].path.is_empty(), "in range: it comes");
        w.monsters.list[0].path.clear();
        w.monsters.list[0].pos = Pos::new(3 + SIGHT + 1, 3, Z);
        let about = w.quarry_about();
        w.monsters_think(&about);
        assert!(!heads_for_citizen(&w), "out of range: it roams instead");
        w.monsters.list[0].pos = Pos::new(11, 3, Z);
        w.map.set(
            Pos::new(7, 3, Z),
            crate::Tile::new(crate::material::STONE, crate::Shape::Wall),
        );
        let about = w.quarry_about();
        w.monsters_think(&about);
        assert!(!heads_for_citizen(&w), "behind a wall: it roams instead");
    }

    #[test]
    fn a_citizen_out_of_sight_of_a_great_beast_does_not_react() {
        let (mut w, ids) = knot(2);
        beast(&mut w, 30);
        w.citizens.get_mut(ids[1]).unwrap().pos = Pos::new(3, 3 + SIGHT + 1, Z);
        w.monsters.list[0].pos = Pos::new(3 + SIGHT, 3, Z);
        let seen_before = w.citizens.get(ids[1]).unwrap().path.clone();
        w.citizens_meet_monsters();
        assert_eq!(w.citizens.get(ids[1]).unwrap().path, seen_before);
        assert!(!w.sees(w.citizens.get(ids[1]).unwrap().pos, w.monsters.list[0].pos));
        assert!(w.sees(w.citizens.get(ids[0]).unwrap().pos, w.monsters.list[0].pos));
    }

    #[test]
    fn a_cave_spider_still_hunts_only_what_it_sees() {
        let (mut w, _) = knot(1);
        w.add_monster(Monster::cave_spider(Pos::new(3 + SIGHT + 1, 3, Z), 0));
        w.tick = 0;
        let id = u64::from(w.monsters.list[0].id);
        while !(w.tick + id).is_multiple_of(THINK) {
            w.tick += 1;
        }
        let about = w.quarry_about();
        w.monsters_think(&about);
        assert!(w.monsters.list[0].path.is_empty());
    }

    #[test]
    fn a_great_beast_with_no_one_in_sight_roams_without_beelining_to_the_fort() {
        let (mut w, ids) = knot(1);
        beast(&mut w, 30);
        let home = w.citizens.get(ids[0]).unwrap().pos;
        let start = Pos::new(35, 12, Z);
        w.monsters.list[0].pos = start;
        let mut seen = std::collections::HashSet::new();
        let mut gaps = Vec::new();
        for _ in 0..400 {
            w.tick += 1;
            let at = w.monsters.list[0].pos;
            if w.sees(home, at) {
                break;
            }
            let about = w.quarry_about();
            w.monsters_think(&about);
            w.monsters_move();
            let at = w.monsters.list[0].pos;
            assert!(w.map.walkable(at), "stays on walkable ground");
            seen.insert(at);
            gaps.push(distance(at, home));
        }
        assert_ne!(w.monsters.list[0].pos, start, "it moved");
        assert!(seen.len() > 5, "it roams over many tiles");
        assert!(
            gaps.windows(2).any(|g| g[1] > g[0]),
            "it sometimes walks away from the fort: no beeline"
        );
    }

    #[test]
    fn a_roaming_beast_attacks_once_a_citizen_is_within_sight() {
        let (mut w, ids) = knot(1);
        beast(&mut w, 30);
        let home = w.citizens.get(ids[0]).unwrap().pos;
        w.monsters.list[0].pos = Pos::new(home.x + SIGHT, home.y, Z);
        w.tick = 0;
        let id = u64::from(w.monsters.list[0].id);
        while !(w.tick + id).is_multiple_of(THINK) {
            w.tick += 1;
        }
        w.monsters.list[0].path = vec![Pos::new(home.x + SIGHT, home.y + 1, Z)];
        let about = w.quarry_about();
        w.monsters_think(&about);
        let path = &w.monsters.list[0].path;
        assert!(!path.is_empty());
        assert!(
            path[0].x < home.x + SIGHT || path.len() > 1,
            "its path now leads toward the citizen"
        );
        assert_eq!(
            path[0],
            *path.iter().min_by_key(|p| distance(**p, home)).unwrap()
        );
    }

    #[test]
    fn a_cave_spider_does_not_go_for_one_beyond_its_leash_though_in_sight() {
        let (mut w, _) = knot(1);
        w.add_monster(Monster::cave_spider(Pos::new(8, 3, Z), 0));
        w.monsters.list[0].lair = Pos::new(3 + LEASH + 5, 3, Z);
        w.tick = 0;
        let id = u64::from(w.monsters.list[0].id);
        while !(w.tick + id).is_multiple_of(THINK) {
            w.tick += 1;
        }
        let about = w.quarry_about();
        w.monsters_think(&about);
        assert!(w.sees(Pos::new(8, 3, Z), Pos::new(3, 3, Z)));
        assert!(w.monsters.list[0].path.is_empty());
    }

    fn fnv_of(m: &Monsters) -> u64 {
        let mut h = crate::world::Fnv::new();
        m.hash_into(&mut h);
        h.finish()
    }

    #[test]
    fn what_the_monsters_hold_goes_into_the_state_hash() {
        let (mut w, _) = knot(1);
        let none = fnv_of(&w.monsters);
        assert_ne!(none, crate::world::Fnv::new().finish(), "counts go in");
        beast(&mut w, 30);
        let one = fnv_of(&w.monsters);
        assert_ne!(one, none, "a monster");
        w.monsters.held.push(Held::Forgotten);
        assert_ne!(fnv_of(&w.monsters), one, "a held threat");
    }

    /// A megabeast of the lore bound in cavern layer 2, three cells from
    /// the site.
    fn bound_beast(w: &mut World) {
        let (_, _, sz) = w.map.size();
        w.map.set(
            Pos::new(0, 0, sz - 1),
            Tile::new(material::STONE, Shape::Floor),
        );
        let site = w.world_map.site;
        w.people.lore.beasts = vec![crate::beast::Megabeast {
            name: "Bound".to_string(),
            kind: BeastKind::Giant,
            lair: (site.0 + 3, site.1),
            woke: 5,
            kills: 0,
            slain: None,
            layer: 2,
            freed: None,
        }];
    }

    #[test]
    fn a_cavern_opened_in_the_first_year_holds_its_wakings_and_frees_the_bound_beast() {
        let (mut w, _) = knot(1);
        bound_beast(&mut w);
        let at = Pos::new(5, 5, Z);
        assert!(w.in_grace_year());
        w.cavern_opened(1, at);
        assert_eq!(
            w.monsters.held,
            [Held::Fauna(1, at), Held::Forgotten, Held::Beast(0)]
        );
        assert!(w.monsters.list.is_empty(), "nothing wakes yet");
        assert_eq!(w.people.lore.beasts[0].freed, Some(w.people.year));
    }

    #[test]
    fn a_beast_that_comes_in_the_first_year_is_held_once() {
        let (mut w, _) = knot(1);
        bound_beast(&mut w);
        w.beast_comes(0);
        w.beast_comes(0);
        assert_eq!(w.monsters.held, [Held::Beast(0)]);
        assert!(w.monsters.list.is_empty());
    }

    #[test]
    fn a_beast_comes_to_the_colony_once_the_first_year_is_out() {
        let (mut w, _) = knot(1);
        bound_beast(&mut w);
        w.tick = YEAR_TICKS;
        w.set_threat_budget_for_tests(10_000);
        w.beast_comes(0);
        assert!(w.monsters.held.is_empty());
        assert_eq!(w.monsters.list.len(), 1, "it came");
        assert!(
            w.events()
                .iter()
                .any(|e| matches!(e, Event::BeastComes { .. }))
        );
    }

    #[test]
    fn a_held_beast_the_budget_cannot_pay_for_waits_and_comes_once_it_can() {
        let (mut w, _) = knot(1);
        bound_beast(&mut w);
        w.monsters.held = vec![Held::Beast(0)];
        w.tick = YEAR_TICKS;
        w.set_threat_budget_for_tests(0);
        w.release_held();
        assert_eq!(w.monsters.held, [Held::Beast(0)], "still held");
        assert!(w.monsters.list.is_empty());
        w.set_threat_budget_for_tests(10_000);
        w.release_held();
        assert!(w.monsters.held.is_empty());
        assert_eq!(w.monsters.list.len(), 1, "it came");
    }

    #[test]
    fn a_beast_the_daily_roll_brings_is_not_held_when_turned_away() {
        let (mut w, _) = knot(1);
        bound_beast(&mut w);
        w.tick = YEAR_TICKS;
        w.set_threat_budget_for_tests(0);
        assert!(w.beast_comes(0), "the director held it back");
        assert!(w.monsters.held.is_empty());
        assert!(w.monsters.list.is_empty());
    }

    #[test]
    fn the_held_threats_come_out_with_the_first_year() {
        let (mut w, _) = knot(1);
        bound_beast(&mut w);
        let at = Pos::new(5, 5, Z);
        w.monsters.held = vec![Held::Beast(0), Held::Demon(at)];
        w.tick = YEAR_TICKS;
        w.set_threat_budget_for_tests(10_000);
        w.release_held();
        assert!(w.monsters.held.is_empty());
        assert!(w.monsters.deep_broken, "the demon woke");
        assert_eq!(w.monsters.list.len(), 2, "the beast and the demon");
    }

    fn deep_world() -> (World, Pos) {
        let (mut w, _) = knot(1);
        w.map.set(
            Pos::new(5, 5, 0),
            crate::Tile::new(material::DEEP_ROCK, crate::Shape::Wall),
        );
        (w, Pos::new(5, 5, 1))
    }

    #[test]
    fn breaking_the_deep_in_the_first_year_holds_one_demon() {
        let (mut w, at) = deep_world();
        w.note_deep(at);
        w.note_deep(at);
        assert_eq!(w.monsters.held, [Held::Demon(at)], "held, and only once");
        assert!(!w.monsters.deep_broken && w.monsters.list.is_empty());
    }

    #[test]
    fn breaking_the_deep_after_the_first_year_lets_the_demon_up_once() {
        let (mut w, at) = deep_world();
        w.tick = YEAR_TICKS;
        w.note_deep(at);
        assert!(w.monsters.deep_broken);
        assert_eq!(w.monsters.list.len(), 1);
        w.note_deep(at);
        assert_eq!(w.monsters.list.len(), 1, "once in a world");
    }

    #[test]
    fn a_broken_deep_lets_no_second_demon_up_though_none_is_held() {
        let (mut w, at) = deep_world();
        w.tick = YEAR_TICKS;
        w.monsters.deep_broken = true;
        w.note_deep(at);
        assert!(w.monsters.list.is_empty());
    }

    #[test]
    fn a_megabeast_goes_home_after_its_stay_and_the_held_come_after_the_first_year() {
        let (mut w, _) = knot(1);
        beast(&mut w, 30);
        let came = w.monsters.list[0].came;
        w.tick = came + STAY_DAYS * DAY_TICKS - 1;
        w.monsters_day();
        assert_eq!(w.monsters.list.len(), 1, "still staying");
        w.tick = came + STAY_DAYS * DAY_TICKS;
        w.monsters_day();
        assert!(w.monsters.list.is_empty(), "it has gone home");
        w.monsters.held = vec![Held::Demon(Pos::new(5, 5, Z))];
        w.tick = YEAR_TICKS;
        w.monsters_day();
        assert!(w.monsters.held.is_empty() && w.monsters.deep_broken);
    }

    #[test]
    fn a_fighter_killed_on_their_own_beat_does_not_strike() {
        let (mut w, ids) = knot(1);
        let at = w.citizens.get(ids[0]).expect("live").pos;
        w.place_true_demon(Stuff::Iron, at.offset(1, 0, 0));
        w.monsters.list[0].id = ids[0].index();
        w.citizens.get_mut(ids[0]).expect("live").body = Body::of_harm(crate::world::HEALTH - 1);
        for beat in 0..20 {
            w.tick = beat * STRIKE_TICKS + STRIKE_TICKS - u64::from(ids[0].index()) % STRIKE_TICKS;
            let about = w.quarry_about();
            w.monsters_trade_blows(&about, &ids);
        }
        assert!(w.citizens.get(ids[0]).is_none(), "the demon killed them");
    }

    #[test]
    fn a_cave_spider_goes_for_one_within_its_leash() {
        let (mut w, _) = knot(1);
        w.add_monster(Monster::cave_spider(Pos::new(8, 3, Z), 0));
        w.monsters.list[0].lair = Pos::new(3 + LEASH - 2, 3, Z);
        w.tick = 0;
        let id = u64::from(w.monsters.list[0].id);
        while !(w.tick + id).is_multiple_of(THINK) {
            w.tick += 1;
        }
        let about = w.quarry_about();
        w.monsters_think(&about);
        assert!(!w.monsters.list[0].path.is_empty(), "it comes");
    }

    #[test]
    fn a_roaming_beast_wanders_on_a_walk_seeded_by_the_tick_and_itself() {
        let (mut w, _) = knot(1);
        beast(&mut w, 30);
        let start = Pos::new(35, 12, Z);
        w.monsters.list[0].pos = start;
        for (tick, num) in [
            (1000, 3),
            (1001, 5),
            (1002, 6),
            (1003, 9),
            (1004, 12),
            (1005, 255),
        ] {
            w.monsters.list[0].id = num;
            let id = u64::from(num);
            w.tick = tick;
            while !(w.tick + id).is_multiple_of(THINK) {
                w.tick += 1;
            }
            w.monsters.list[0].path.clear();
            let mut rng = Rng::mixed(w.tick ^ WANDER_SALT ^ id);
            let walk = w.roam_path(&mut rng, start);
            let about = w.quarry_about();
            w.monsters_think(&about);
            assert_eq!(w.monsters.list[0].path, walk, "tick {}", w.tick);
        }
    }

    #[test]
    fn a_roam_takes_as_many_steps_as_drawn() {
        let w = testkit::hall();
        for seed in 0..20 {
            let steps = Rng::mixed(seed).range_i32(ROAM.0, ROAM.1) as usize;
            let walk = w.roam_path(&mut Rng::mixed(seed), Pos::new(20, 8, Z));
            assert_eq!(walk.len(), steps, "seed {seed}");
        }
    }

    #[test]
    fn a_boxed_in_roam_turns_three_times_and_gives_up() {
        let mut w = testkit::hall();
        let at = Pos::new(20, 8, Z);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx, dy) != (0, 0) {
                    w.map.set(
                        at.offset(dx, dy, 0),
                        crate::Tile::new(material::STONE, crate::Shape::Wall),
                    );
                }
            }
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut rng = Rng::mixed(7);
            let walk = w.roam_path(&mut rng, at);
            sender.send((walk, rng.next_u64())).ok();
        });
        let (walk, next) = receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("a walk with nowhere to go still ends");
        assert!(walk.is_empty());
        let mut rng = Rng::mixed(7);
        rng.range_i32(ROAM.0, ROAM.1);
        for _ in 0..=3 {
            rng.range_i32(0, 8);
        }
        assert_eq!(next, rng.next_u64(), "one heading and three turns drawn");
    }

    #[test]
    fn a_monster_is_made_of_what_its_kind_and_name_say() {
        let mut w = testkit::hall();
        let at = Pos::new(11, 3, Z);
        w.put_beast_for_tests(at);
        w.put_beast_for_tests(at);
        let made = w.monsters.list[1].clone();
        assert_eq!(made.breed, MonsterBreed::Megabeast(1), "the new lore beast");

        w.people.lore.beasts[1].kind = BeastKind::Roc;
        assert_eq!(w.monster_stuff(&made), Stuff::Feather);

        let odd = (0..)
            .map(|i| format!("Ish{i}"))
            .find(|n| stuff_of(0, Source::Forgotten(n)).is_mythical())
            .expect("some are");
        let f = Monster::new(MonsterBreed::Forgotten, odd.clone(), at, 0);
        assert_eq!(w.monster_stuff(&f), stuff_of(0, Source::Forgotten(&odd)));
    }

    #[test]
    fn a_forgotten_beast_wakes_in_time_in_an_opened_cavern() {
        let mut w = testkit::hall();
        let floor = Tile::new(material::CAVERN_FLOORS[0], Shape::Floor);
        w.map.set(Pos::new(20, 8, Z), floor);
        w.caverns_found[0] = true;
        for tick in 0..100 {
            w.tick = tick;
            w.wake_forgotten_beast();
        }
        assert_eq!(w.monsters.list.len(), 1, "one a year");
        assert_eq!(w.monsters.list[0].breed, MonsterBreed::Forgotten);
        assert_eq!(w.monsters.list[0].pos, Pos::new(20, 8, Z));
    }

    #[test]
    fn the_moment_the_deep_is_broken_decides_which_demon_comes_up() {
        let names: std::collections::BTreeSet<String> = (0..64)
            .map(|tick| {
                let mut w = testkit::hall();
                w.tick = tick;
                w.wake_demon(Pos::new(11, 3, Z));
                w.monsters.list[0].name.clone()
            })
            .collect();
        assert!(names.len() > 48, "{}", names.len());
    }
}
