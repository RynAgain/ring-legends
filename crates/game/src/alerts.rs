//! Warnings for things that need the player: deaths, citizens close to
//! dying, supplies running out and citizens with nothing to do. Built
//! fresh from the world each time; [`Watch`] only remembers what the
//! world forgets (recent deaths, how long someone has stood idle).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sim::{AutoPart, CitizenId, Death, Event, LifeStage, Need, Pos, Stage, Subject, World};

use crate::action::Action;
use crate::planner;
use crate::units;

/// Ticks a death stays on the list.
pub const DEATH_SHOWN: u64 = 1_500;
/// Ticks a citizen must stand idle before they count as having nothing
/// to do, so the gaps between jobs do not raise it.
pub const IDLE_AFTER: u64 = 300;
/// Units of food, and of drink, each citizen should have in store.
pub const LOW_PER_CITIZEN: u32 = 10;
/// Deaths listed one by one before the rest are summed up.
const DEATHS_LISTED: usize = 3;
/// What is said of a baby or child lost, in place of a death.
pub const SPIRITED: &str = "Spirited away by a higher power";
/// Ticks between looks at the alerts that come from the colony's state,
/// to note in the log when one first appears.
const LOG_EVERY: u64 = 10;
/// Entries the news log keeps; the oldest go first.
const LOG_KEPT: usize = 1_000;
/// The file in a world's folder that keeps the settings.
const SETTINGS_FILE: &str = "alerts.txt";

/// What an alert is about. The first ten are urgent (they get the loud
/// banner and can pause the game) except a citizen lost: no death is
/// urgent, but that one can still pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    RaidSeen,
    RaidersOnMap,
    /// A siege army's way of getting in.
    Siege,
    /// A megabeast walked onto the map.
    BeastComes,
    /// A forgotten beast woke in a cavern.
    ForgottenBeast,
    /// The deep realm was broken into.
    StirsBelow,
    RaidLeft,
    RulerDead,
    /// A citizen crushed or slain.
    CitizenLost,
    FireStarted,
    /// Any other death, or a child spirited away.
    Death,
    /// A citizen lost control.
    Broke,
    /// A post lost its holder.
    PostEmpty,
    /// A rank, a noble or a noble's demand.
    Noble,
    /// A crime done, solved or judged.
    Crime,
    /// Miners broke into a cavern.
    Cavern,
    /// A dig let a lake or river in.
    StruckWater,
    /// A deed in a town the colony knows, heard from afar.
    Afar,
    /// Thieves or snatchers seen near the colony.
    ThiefSeen,
    /// An aggressive giant animal came near.
    GiantSeen,
    /// A child carried off.
    ChildTaken,
    /// An ambush sprang.
    Ambush,
    /// A book destroyed or carried off.
    BookLost,
    /// Somebody finished a book of their own wish.
    BookWritten,
    /// A craftsman's strange mood, and what came of it.
    Inspired,
    /// An artifact of the lore reached the colony.
    ArtifactCame,
    /// A caster's strain passed the point that taints the land.
    StrainHigh,
    /// A citizen came under a curse.
    Cursed,
    /// A citizen put on the First Star.
    RingWorn,
    /// The First Star came off its wearer, or left the colony.
    RingTaken,
    /// An envoy, or a citizen, wants the First Star.
    RingWanted,
    /// The wearer of the First Star holds every skill at the top.
    Keeper,
    /// The auto fort did something.
    Auto,
    /// Hungry, thirsty or tired citizens.
    Needs,
    /// Food or drink running low.
    Supplies,
    Idle,
    /// Not enough beds.
    NoBeds,
    /// Food stock lasts too few days.
    FoodDays,
    /// Drink stock lasts too few days.
    DrinkDays,
    /// Fewer seats than eaters.
    SeatsShort,
    /// A workshop with orders and no input.
    Starved,
    /// A store nearly full.
    StoreFull,
    /// Machines short of power.
    PowerShort,
    /// No water in reach, or pumps stopped.
    WaterShort,
    /// Citizens in tattered clothes.
    Ragged,
    /// Too few winter clothes, with the cold near.
    NoWinterClothes,
}

/// Which fix a policy alert asks for, for the fix buttons to fill in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixKind {
    Beds,
    Food,
    Drink,
    Seats,
    Workshop,
    /// A workshop that needs a bay. Needs panel only.
    Bay,
    Store,
    Power,
    Water,
    Clothes,
    WinterClothes,
}

impl FixKind {
    pub fn alert_kind(self) -> Kind {
        match self {
            FixKind::Beds => Kind::NoBeds,
            FixKind::Food => Kind::FoodDays,
            FixKind::Drink => Kind::DrinkDays,
            FixKind::Seats => Kind::SeatsShort,
            FixKind::Workshop | FixKind::Bay => Kind::Starved,
            FixKind::Store => Kind::StoreFull,
            FixKind::Power => Kind::PowerShort,
            FixKind::Water => Kind::WaterShort,
            FixKind::Clothes => Kind::Ragged,
            FixKind::WinterClothes => Kind::NoWinterClothes,
        }
    }

    /// The auto fort part that works on this.
    fn part(self) -> AutoPart {
        match self {
            FixKind::Beds | FixKind::Seats | FixKind::Bay | FixKind::Store => AutoPart::Layout,
            FixKind::Food | FixKind::Drink => AutoPart::Food,
            FixKind::Workshop => AutoPart::Production,
            FixKind::Power | FixKind::Water => AutoPart::Machines,
            FixKind::Clothes | FixKind::WinterClothes => AutoPart::Clothing,
        }
    }
}

impl Kind {
    pub const ALL: [Kind; 46] = [
        Kind::RaidSeen,
        Kind::RaidersOnMap,
        Kind::Siege,
        Kind::BeastComes,
        Kind::ForgottenBeast,
        Kind::StirsBelow,
        Kind::RaidLeft,
        Kind::RulerDead,
        Kind::CitizenLost,
        Kind::FireStarted,
        Kind::Death,
        Kind::Broke,
        Kind::PostEmpty,
        Kind::Noble,
        Kind::Crime,
        Kind::Cavern,
        Kind::StruckWater,
        Kind::Afar,
        Kind::ThiefSeen,
        Kind::GiantSeen,
        Kind::ChildTaken,
        Kind::Ambush,
        Kind::BookLost,
        Kind::BookWritten,
        Kind::Inspired,
        Kind::ArtifactCame,
        Kind::StrainHigh,
        Kind::Cursed,
        Kind::RingWorn,
        Kind::RingTaken,
        Kind::RingWanted,
        Kind::Keeper,
        Kind::Auto,
        Kind::Needs,
        Kind::Supplies,
        Kind::Idle,
        Kind::NoBeds,
        Kind::FoodDays,
        Kind::DrinkDays,
        Kind::SeatsShort,
        Kind::Starved,
        Kind::StoreFull,
        Kind::PowerShort,
        Kind::WaterShort,
        Kind::Ragged,
        Kind::NoWinterClothes,
    ];

    fn is_death(self) -> bool {
        matches!(self, Kind::Death | Kind::CitizenLost)
    }

    /// Urgent kinds: the loud look, and a pause setting. A death is never
    /// urgent, however it came.
    pub fn urgent(self) -> bool {
        self <= Kind::FireStarted && self != Kind::CitizenLost
    }

    /// Kinds with a pause setting: the urgent ones, a citizen lost, and
    /// the magic ones.
    pub fn can_pause(self) -> bool {
        self.urgent() || self == Kind::CitizenLost || self.magic()
    }

    /// Kinds from the ring, curses, strain and artifacts.
    fn magic(self) -> bool {
        (Kind::Inspired..=Kind::Keeper).contains(&self)
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::RaidSeen => "Raid seen",
            Kind::RaidersOnMap => "Raiders on map",
            Kind::Siege => "Siege",
            Kind::BeastComes => "Beast comes",
            Kind::ForgottenBeast => "Forgotten beast",
            Kind::StirsBelow => "Something stirs below",
            Kind::RaidLeft => "Raid left",
            Kind::RulerDead => "Ruler dead",
            Kind::CitizenLost => "Crushed or slain",
            Kind::FireStarted => "Fire started",
            Kind::Death => "Deaths",
            Kind::Broke => "Breakdowns",
            Kind::PostEmpty => "Post empty",
            Kind::Noble => "Nobles",
            Kind::Crime => "Crimes",
            Kind::Cavern => "Caverns",
            Kind::StruckWater => "Struck water",
            Kind::Afar => "Word from afar",
            Kind::ThiefSeen => "Thief seen",
            Kind::GiantSeen => "Giant beast seen",
            Kind::ChildTaken => "Child taken",
            Kind::Ambush => "Ambush!",
            Kind::BookLost => "Books lost",
            Kind::BookWritten => "Books written",
            Kind::Inspired => "Artifact inspired",
            Kind::ArtifactCame => "Artifact came",
            Kind::StrainHigh => "Strain high",
            Kind::Cursed => "Cursed",
            Kind::RingWorn => "Ring worn",
            Kind::RingTaken => "Ring off or taken",
            Kind::RingWanted => "Ring wanted",
            Kind::Keeper => "Keeper",
            Kind::Auto => "Auto fort",
            Kind::Needs => "Needs",
            Kind::Supplies => "Supplies",
            Kind::Idle => "Idle citizens",
            Kind::NoBeds => "Beds short",
            Kind::FoodDays => "Food days low",
            Kind::DrinkDays => "Drink days low",
            Kind::SeatsShort => "Seats short",
            Kind::Starved => "Workshop starved",
            Kind::StoreFull => "Store full",
            Kind::PowerShort => "Power short",
            Kind::WaterShort => "Water short",
            Kind::Ragged => "Tattered clothes",
            Kind::NoWinterClothes => "Winter clothes",
        }
    }

    /// Comes from an event, rather than from how the colony stands now.
    fn is_event(self) -> bool {
        self <= Kind::Auto
    }
}

/// What the player chose: which kinds pause the game, and which show in
/// the news log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pause: [bool; Kind::ALL.len()],
    shown: [bool; Kind::ALL.len()],
}

impl Default for Settings {
    fn default() -> Self {
        let mut pause = [false; Kind::ALL.len()];
        for kind in [Kind::RaidSeen, Kind::RaidersOnMap, Kind::RulerDead] {
            pause[kind as usize] = true;
        }
        Settings {
            pause,
            shown: [true; Kind::ALL.len()],
        }
    }
}

impl Settings {
    pub fn pauses(&self, kind: Kind) -> bool {
        self.pause[kind as usize]
    }

    pub fn shows(&self, kind: Kind) -> bool {
        self.shown[kind as usize]
    }

    /// Only kinds with a pause setting can pause the game.
    pub fn toggle_pause(&mut self, kind: Kind) {
        if kind.can_pause() {
            self.pause[kind as usize] ^= true;
        }
    }

    pub fn toggle_shown(&mut self, kind: Kind) {
        self.shown[kind as usize] ^= true;
    }

    fn to_text(&self) -> String {
        let bits = |v: &[bool]| {
            v.iter()
                .map(|&b| if b { '1' } else { '0' })
                .collect::<String>()
        };
        format!("pause {}\nshown {}\n", bits(&self.pause), bits(&self.shown))
    }

    /// Settings from the text of a file; anything unreadable keeps the
    /// default.
    fn from_text(text: &str) -> Settings {
        let mut out = Settings::default();
        for line in text.lines() {
            let Some((name, bits)) = line.split_once(' ') else {
                continue;
            };
            let target = match name {
                "pause" => &mut out.pause,
                "shown" => &mut out.shown,
                _ => continue,
            };
            let mut bits: Vec<bool> = bits.chars().map(|c| c == '1').collect();
            // A file from before one of these had a kind, the oldest first.
            for (missing, new) in [
                (3, Kind::StruckWater),
                (2, Kind::BookWritten),
                (1, Kind::NoWinterClothes),
            ] {
                if bits.len() + missing == target.len() {
                    bits.insert(new as usize, target[new as usize]);
                }
            }
            if bits.len() == target.len() {
                target.copy_from_slice(&bits);
            }
        }
        out
    }

    /// The settings kept in a world's folder, else the defaults.
    pub fn load(dir: &Path) -> Settings {
        std::fs::read_to_string(dir.join(SETTINGS_FILE))
            .map_or_else(|_| Settings::default(), |t| Settings::from_text(&t))
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(SETTINGS_FILE), self.to_text())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub text: String,
    /// Where clicking it looks.
    pub at: Option<Pos>,
    pub urgent: bool,
    pub kind: Kind,
    /// What the Fix button asks for, on a policy alert.
    pub fix: Option<FixKind>,
    /// The auto fort is working on it, so the alert only says so.
    pub auto: bool,
    /// Tells apart alerts of one kind (which need, food or drink).
    sub: u8,
    /// The piece of news it tells, none for one about a state.
    news: Option<u32>,
    /// The unit the alert is about, to look where it is now.
    pub unit: Option<units::Unit>,
}

impl Alert {
    /// What clicking the alert does: look at the unit it is about where
    /// it is now, else at the place it names.
    pub fn go(&self) -> Option<Action> {
        go_to(self.unit, self.at)
    }

    /// What the X on the alert clears.
    pub fn mark(&self) -> Mark {
        match self.news {
            Some(id) => Mark::News(id),
            None if self.kind == Kind::Death => Mark::OlderDeaths,
            None => Mark::State(self.kind, self.sub, self.urgent),
        }
    }

    /// Urgent kinds get the stronger banner.
    pub fn loud(&self) -> bool {
        self.kind.urgent()
    }
}

/// Which alert to clear from the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    News(u32),
    /// Those summed up under the deaths listed one by one.
    OlderDeaths,
    State(Kind, u8, bool),
}

/// The page a news line is about, for the line to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Citizen(CitizenId),
    Subject(Subject),
}

/// One line of the news log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub date: String,
    pub kind: Kind,
    pub text: String,
    pub at: Option<Pos>,
    pub page: Option<Page>,
    pub unit: Option<units::Unit>,
}

impl Entry {
    /// What clicking the line does: see [`Alert::go`].
    pub fn go(&self) -> Option<Action> {
        go_to(self.unit, self.at)
    }
}

pub(crate) fn go_to(unit: Option<units::Unit>, at: Option<Pos>) -> Option<Action> {
    match (unit, at) {
        (Some(unit), Some(was)) => Some(Action::Units(units::Click::Jump(unit, was))),
        (_, at) => at.map(Action::Goto),
    }
}

/// An event that is still on the banner.
#[derive(Debug)]
struct Recent {
    id: u32,
    tick: u64,
    kind: Kind,
    text: String,
    at: Option<Pos>,
    unit: Option<units::Unit>,
}

/// What the last look at the magic state found, to tell what changed.
#[derive(Debug, Default)]
struct MagicSeen {
    cursed: BTreeSet<CitizenId>,
    strained: BTreeSet<CitizenId>,
    wanters: BTreeSet<CitizenId>,
    ring_here: bool,
    wearer: Option<CitizenId>,
    keeper: Option<CitizenId>,
}

/// A great monster that came into the fort's map: what the page that
/// opens is about, and who saw it first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Arrival {
    pub kind: Kind,
    pub great: crate::beastlore::Great,
    pub witness: Option<CitizenId>,
}

/// The great monster standing nearest `at`, and the citizen nearest it.
fn arrival_at(world: &World, kind: Kind, at: Option<Pos>) -> Option<Arrival> {
    if !matches!(
        kind,
        Kind::BeastComes | Kind::ForgottenBeast | Kind::StirsBelow
    ) {
        return None;
    }
    let at = at?;
    let dist = |p: Pos| (p.x - at.x).abs().max((p.y - at.y).abs()) + (p.z - at.z).abs() * 4;
    let m = world
        .monsters()
        .iter()
        .filter(|m| !m.breed.is_fauna())
        .min_by_key(|m| (dist(m.pos), m.id))?;
    let great = match m.breed {
        sim::MonsterBreed::Megabeast(id) => crate::beastlore::Great::Lore(id),
        _ => crate::beastlore::Great::Monster(m.id),
    };
    let witness = world
        .citizens()
        .iter()
        .min_by_key(|(id, c)| (dist(c.pos), *id))
        .map(|(id, _)| id);
    Some(Arrival {
        kind,
        great,
        witness,
    })
}

#[derive(Debug, Default)]
pub struct Watch {
    recent: Vec<Recent>,
    /// The id of the next piece of news.
    next_news: u32,
    /// State alerts the player cleared, until the state ends.
    cleared: BTreeSet<(Kind, u8, bool)>,
    idle_since: BTreeMap<CitizenId, u64>,
    log: Vec<Entry>,
    /// State alerts showing at the last look, so the log notes each
    /// only when it appears.
    active: BTreeSet<(Kind, u8, bool)>,
    settings: Settings,
    pause_for: Option<Kind>,
    /// A great monster that just came, whose page opens at once.
    arrival: Option<Arrival>,
    /// The tick of the last read of the planner's report.
    policy_seen: Option<u64>,
    /// Alerts for unmet policy, rebuilt with that read.
    policy: Vec<Alert>,
    /// The curses, strain and ring as last seen; none before the first look.
    magic: Option<MagicSeen>,
}

impl Watch {
    /// A watch that keeps the player's settings.
    pub fn with_settings(settings: Settings) -> Watch {
        Watch {
            settings,
            ..Watch::default()
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    /// The kind that asked for a pause since the last call, if any.
    pub fn take_pause(&mut self) -> Option<Kind> {
        self.pause_for.take()
    }

    /// The great monster that came since the last call, if any. Its page
    /// opens and the game pauses whatever the pause settings say.
    pub(crate) fn take_arrival(&mut self) -> Option<Arrival> {
        self.arrival.take()
    }

    /// The log, newest first, without the kinds the player filtered out.
    pub fn log(&self) -> impl Iterator<Item = &Entry> {
        self.log
            .iter()
            .rev()
            .filter(|e| self.settings.shows(e.kind))
    }

    /// Notes this tick's events and who is idle. Call after every step.
    pub fn observe(&mut self, world: &World) {
        self.note(world, world.events());
        let now = world.tick();
        self.idle_since
            .retain(|&id, _| world.citizens().get(id).is_some_and(|c| c.idle()));
        for (id, c) in world.citizens().iter() {
            if c.idle() {
                self.idle_since.entry(id).or_insert(now);
            }
        }
        if self
            .policy_seen
            .is_none_or(|t| now < t || now - t >= planner::REFRESH_TICKS)
        {
            self.look_at_policy(world);
        }
        if now.is_multiple_of(LOG_EVERY) {
            self.log_new_states(world);
            self.look_at_magic(world);
        }
    }

    /// Reads the planner's report and builds the alerts for what the
    /// colony fails to meet. Once a planner refresh, not every frame.
    fn look_at_policy(&mut self, world: &World) {
        let snap = planner::Snapshot::take(world);
        let mut out: Vec<Alert> = planner::gaps(&snap)
            .into_iter()
            .map(|g| policy_alert(world, g.what, g.text, g.bad, g.at))
            .collect();
        let ragged = world.tattered_count();
        if ragged > 0 {
            let bad = ragged * 4 >= world.citizens().len();
            let text = format!("{} in tattered clothes", citizens(ragged));
            out.push(policy_alert(world, FixKind::Clothes, text, bad, None));
        }
        self.policy = out;
        self.policy_seen = Some(snap.tick);
    }

    /// Puts each event that makes news on the banner and in the log, and
    /// asks for a pause when the player set one for its kind.
    pub(crate) fn note(&mut self, world: &World, events: &[Event]) {
        for e in events {
            let said = magic_news(world, e)
                .or_else(|| news(world, e).map(|(kind, text, at)| (kind, text, at, None)));
            if let Some((kind, text, at, page)) = said {
                self.announce(world, kind, text, at, page);
            }
        }
        let now = world.tick();
        self.recent.retain(|r| now - r.tick < DEATH_SHOWN);
    }

    /// Logs one piece of news, puts it on the banner and asks for a pause
    /// when the player set one for its kind.
    fn announce(
        &mut self,
        world: &World,
        kind: Kind,
        text: String,
        at: Option<Pos>,
        page: Option<Page>,
    ) {
        self.add_log(world, kind, &text, at, page);
        if self.arrival.is_none() {
            self.arrival = arrival_at(world, kind, at);
        }
        if self.settings.pauses(kind) && self.pause_for.is_none() {
            self.pause_for = Some(kind);
        }
        let id = self.next_news;
        self.next_news += 1;
        self.recent.push(Recent {
            id,
            tick: world.tick(),
            kind,
            text,
            at,
            unit: units::subject(world, kind, at),
        });
    }

    /// Notes what changed in curses, strain and the ring since the last
    /// look. The first look only records, so a loaded colony does not
    /// announce what it already had.
    fn look_at_magic(&mut self, world: &World) {
        let before = self.magic.take();
        let (now, news) = magic_state(world, before.as_ref());
        self.magic = Some(now);
        if before.is_some() {
            for (kind, text, at, page) in news {
                self.announce(world, kind, text, at, page);
            }
        }
    }

    fn add_log(
        &mut self,
        world: &World,
        kind: Kind,
        text: &str,
        at: Option<Pos>,
        page: Option<Page>,
    ) {
        if self.log.len() >= LOG_KEPT {
            self.log.drain(..LOG_KEPT / 10);
        }
        self.log.push(Entry {
            date: crate::hud::date_label(world),
            kind,
            text: text.to_owned(),
            at,
            page,
            unit: units::subject(world, kind, at),
        });
    }

    /// Logs the alerts about the colony's state that were not showing at
    /// the last look.
    fn log_new_states(&mut self, world: &World) {
        let now: Vec<Alert> = self
            .alerts(world)
            .into_iter()
            .filter(|a| !a.kind.is_event())
            .collect();
        let keys: BTreeSet<_> = now.iter().map(|a| (a.kind, a.sub, a.urgent)).collect();
        for a in &now {
            if !self.active.contains(&(a.kind, a.sub, a.urgent)) {
                self.add_log(world, a.kind, &a.text, a.at, None);
            }
        }
        self.cleared.retain(|k| keys.contains(k));
        self.active = keys;
    }

    /// The alerts the player still has to act on: those the auto fort
    /// is handling, or the player cleared, stay out of the stack and its
    /// count.
    pub fn stacked(&self, world: &World) -> Vec<Alert> {
        let mut out = self.alerts(world);
        out.retain(|a| !a.auto && !self.cleared.contains(&(a.kind, a.sub, a.urgent)));
        out
    }

    /// Takes an alert off the stack. News stays in the log; a state alert
    /// comes back once the state has ended and begun again, or got worse.
    pub fn clear(&mut self, mark: Mark) {
        match mark {
            Mark::News(id) => self.recent.retain(|r| r.id != id),
            Mark::OlderDeaths => {
                let older: BTreeSet<u32> =
                    (self.deaths().skip(DEATHS_LISTED)).map(|r| r.id).collect();
                self.recent.retain(|r| !older.contains(&r.id));
            }
            Mark::State(kind, sub, urgent) => {
                self.cleared.insert((kind, sub, urgent));
            }
        }
    }

    /// The deaths on the banner, newest first.
    fn deaths(&self) -> impl Iterator<Item = &Recent> {
        self.recent.iter().rev().filter(|r| r.kind.is_death())
    }

    pub fn alerts(&self, world: &World) -> Vec<Alert> {
        let mut out = Vec::new();
        if world.lost() {
            return out;
        }
        let event_alert = |r: &Recent| Alert {
            text: r.text.clone(),
            at: r.at,
            unit: r.unit,
            urgent: true,
            kind: r.kind,
            fix: None,
            auto: false,
            sub: 0,
            news: Some(r.id),
        };
        for r in self.recent.iter().rev() {
            if !r.kind.is_death() && r.kind != Kind::Auto {
                out.push(event_alert(r));
            }
        }
        let deaths: Vec<&Recent> = self.deaths().collect();
        out.extend(deaths.iter().take(DEATHS_LISTED).map(|r| event_alert(r)));
        if deaths.len() > DEATHS_LISTED {
            out.push(Alert {
                text: format!("{} more deaths", deaths.len() - DEATHS_LISTED),
                at: None,
                urgent: true,
                kind: Kind::Death,
                fix: None,
                auto: false,
                sub: 0,
                news: None,
                unit: None,
            });
        }
        for (i, need) in Need::ALL.into_iter().enumerate() {
            for (stage, urgent) in [(Stage::Critical, true), (Stage::Urgent, false)] {
                let hit: Vec<Pos> = world
                    .citizens()
                    .iter()
                    .filter(|(_, c)| c.needs.stage(need) == stage)
                    .map(|(_, c)| c.pos)
                    .collect();
                if let Some(&at) = hit.first() {
                    out.push(Alert {
                        text: format!("{} {}", hit.len(), state(need, stage)),
                        at: Some(at),
                        urgent,
                        kind: Kind::Needs,
                        fix: None,
                        auto: false,
                        sub: i as u8,
                        news: None,
                        unit: None,
                    });
                }
            }
        }
        let people = world.citizens().len() as u32;
        for (i, (need, what)) in [(Need::Hunger, "Food"), (Need::Thirst, "Drink")]
            .into_iter()
            .enumerate()
        {
            let left: u32 = need.relief().iter().map(|&m| world.stock(m)).sum();
            let watered = need == Need::Thirst && world.water_in_reach();
            let days_say = self
                .policy
                .iter()
                .any(|a| a.kind == [Kind::FoodDays, Kind::DrinkDays][i]);
            if people > 0 && !watered && !days_say && left < people * LOW_PER_CITIZEN {
                out.push(Alert {
                    text: format!("{what} is running low: {left} left"),
                    at: None,
                    urgent: left == 0,
                    kind: Kind::Supplies,
                    fix: None,
                    auto: false,
                    sub: i as u8,
                    news: None,
                    unit: None,
                });
            }
        }
        let now = world.tick();
        let idle: Vec<Pos> = self
            .idle_since
            .iter()
            .filter(|&(&id, &since)| {
                now - since >= IDLE_AFTER && world.stage_of(id) >= LifeStage::Adult
            })
            .filter_map(|(&id, _)| world.citizens().get(id).map(|c| c.pos))
            .collect();
        if let Some(&at) = idle.first() {
            out.push(Alert {
                text: format!("{} with nothing to do", citizens(idle.len())),
                at: Some(at),
                urgent: false,
                kind: Kind::Idle,
                fix: None,
                auto: false,
                sub: 0,
                news: None,
                unit: None,
            });
        }
        out.extend(
            self.policy
                .iter()
                .filter(|a| self.settings.shows(a.kind))
                .cloned(),
        );
        out
    }
}

/// Level of an auto fort part from which it takes over a need.
const AUTO_TAKES_OVER: u8 = 2;

/// An alert for a need not met. With the matching auto fort part at
/// [`AUTO_TAKES_OVER`] or more it only says the auto fort is on it.
fn policy_alert(world: &World, fix: FixKind, text: String, bad: bool, at: Option<Pos>) -> Alert {
    let auto = world.auto_level(fix.part()) >= AUTO_TAKES_OVER;
    Alert {
        text: if auto { format!("{text} (auto)") } else { text },
        at,
        urgent: bad && !auto,
        kind: fix.alert_kind(),
        fix: (!auto).then_some(fix),
        auto,
        sub: 0,
        news: None,
        unit: None,
    }
}

/// What an event is worth telling the player: its kind, words and place.
fn news(world: &World, e: &Event) -> Option<(Kind, String, Option<Pos>)> {
    let town = |id: sim::SettlementId| world.world_map().settlements[usize::from(id)].name.clone();
    Some(match *e {
        Event::AutoDid { at, ref text } => (Kind::Auto, text.clone(), at),
        Event::CitizenDied { at, cause, .. } => {
            let kind = match cause {
                Death::Slain
                | Death::Bled
                | Death::Beaten
                | Death::Strained
                | Death::Trapped
                | Death::Crushed
                | Death::Mauled => Kind::CitizenLost,
                _ => Kind::Death,
            };
            (kind, format!("Died of {}", died_of(cause)), Some(at))
        }
        Event::PostEmpty { post } => (
            Kind::PostEmpty,
            format!(
                "The {} is gone and the post is empty",
                post.name().to_lowercase()
            ),
            None,
        ),
        Event::LeaderElected {
            citizen,
            votes,
            gave_up,
        } => {
            let c = world.citizens().get(citizen);
            let name = c.map_or("Someone".to_string(), |c| {
                crate::hud::citizen_name(world, c)
            });
            let s = if votes == 1 { "" } else { "s" };
            let mut text = format!("{name} was elected leader with {votes} vote{s}");
            if let Some(post) = gave_up {
                text += &format!(" and is no longer {}", post.name().to_lowercase());
            }
            (Kind::Noble, text, c.map(|c| c.pos))
        }
        Event::RankRose { rank } => (
            Kind::Noble,
            format!("The colony rose to a {}", rank.name().to_lowercase()),
            None,
        ),
        Event::MonarchArrived { citizen } => (
            Kind::Noble,
            "The monarch has come to the realm".to_string(),
            world.citizens().get(citizen).map(|c| c.pos),
        ),
        Event::NobleArrived { .. } => (
            Kind::Noble,
            format!(
                "A {} came to the colony",
                world.rank().title().to_lowercase()
            ),
            None,
        ),
        Event::DemandMade { ask, realm } => (
            Kind::Noble,
            format!(
                "The {} of {} demands {}",
                world.noble_title().to_lowercase(),
                world.world_map().factions[usize::from(realm)].name,
                crate::hud::ask_words(ask)
            ),
            None,
        ),
        Event::WarBegun { faction } => (Kind::Noble, war_begun_words(world, faction), None),
        Event::TermsOffered { faction, tribute } => (
            Kind::Noble,
            format!(
                "The {} offers tribute worth {tribute} to end the war",
                realm_name(world, faction)
            ),
            None,
        ),
        Event::WarEnded { faction } => (
            Kind::Noble,
            format!("The war with the {} is over", realm_name(world, faction)),
            None,
        ),
        Event::ReliefCame { faction } => (
            Kind::Noble,
            format!(
                "The army of the {} came to our aid",
                realm_name(world, faction)
            ),
            None,
        ),
        Event::GuildFormed { labor } => {
            (Kind::Noble, format!("A {} formed", guild_name(labor)), None)
        }
        Event::GuildDisbanded { labor } => (
            Kind::Noble,
            format!("The {} fell apart", guild_name(labor)),
            None,
        ),
        Event::GuildHallMet { labor } => (
            Kind::Noble,
            format!("The {} has its hall", guild_name(labor)),
            None,
        ),
        Event::GuildDemandFailed { labor } => (
            Kind::Noble,
            format!("The {} got no hall", guild_name(labor)),
            None,
        ),
        Event::DemandMet { ask } => (
            Kind::Noble,
            format!("Demand met: {}", crate::hud::ask_words(ask)),
            None,
        ),
        Event::DemandFailed { ask } => (
            Kind::Noble,
            format!("Demand failed: {}", crate::hud::ask_words(ask)),
            None,
        ),
        Event::PostDemandMade { post, ask } => (
            Kind::Noble,
            format!(
                "The {} demands {}",
                post.name().to_lowercase(),
                crate::hud::ask_words(ask)
            ),
            None,
        ),
        Event::PostDemandMet { post, ask } => (
            Kind::Noble,
            format!(
                "The {}'s demand met: {}",
                post.name().to_lowercase(),
                crate::hud::ask_words(ask)
            ),
            None,
        ),
        Event::PostDemandFailed { post, ask } => (
            Kind::Noble,
            format!(
                "The {}'s demand failed: {}",
                post.name().to_lowercase(),
                crate::hud::ask_words(ask)
            ),
            None,
        ),
        Event::CrimeCommitted { kind, at, .. } => (
            Kind::Crime,
            format!("{} done by someone unknown", kind.name()),
            Some(at),
        ),
        Event::CrimeSolved { crime, .. } => (
            Kind::Crime,
            if world.crimes().iter().any(|c| c.id == crime && c.awaiting()) {
                "The sheriff named a culprit; the Justice panel awaits your word"
            } else {
                "The sheriff named a culprit"
            }
            .to_owned(),
            None,
        ),
        Event::Sentenced { verdict, .. } => (
            Kind::Crime,
            match verdict {
                sim::Verdict::Jail(days) => format!("A culprit was jailed for {days} days"),
                sim::Verdict::Exile => "A culprit was exiled".to_owned(),
                sim::Verdict::Pardon => "A culprit was pardoned".to_owned(),
            },
            None,
        ),
        Event::Released { .. } => (Kind::Crime, "A prisoner was released".to_owned(), None),
        Event::CitizenSpiritedAway { at, .. } => (Kind::Death, SPIRITED.to_owned(), Some(at)),
        Event::Tantrum { at, broke, .. } => (
            Kind::Broke,
            match broke {
                Some(piece) => format!("Someone lost control and smashed a {}", piece_word(piece)),
                None => "Someone lost control".to_owned(),
            },
            Some(at),
        ),
        Event::RaidSeen {
            from, count, days, ..
        } => (
            Kind::RaidSeen,
            format!(
                "Raiders! {count} from {} are {days} day{} away",
                town(from),
                if days == 1 { "" } else { "s" }
            ),
            None,
        ),
        Event::SneakSeen {
            from,
            at,
            threat,
            count,
        } => match threat {
            sim::Threat::Ambush => (
                Kind::Ambush,
                format!("Ambush! {count} from {} struck", town(from)),
                Some(at),
            ),
            _ => (
                Kind::ThiefSeen,
                format!("{} seen, of {}", threat.name(), town(from)),
                Some(at),
            ),
        },
        Event::ChildTaken { from, at, .. } => (
            Kind::ChildTaken,
            format!("A child was carried off to {}", town(from)),
            Some(at),
        ),
        Event::RaidArrived { from, at, count } => (
            Kind::RaidersOnMap,
            format!("{count} raiders from {} reached the edge", town(from)),
            Some(at),
        ),
        Event::SiegePlan { from, way, at, aim } => (
            Kind::Siege,
            format!(
                "The siege army from {} is {}",
                town(from),
                way.words(sim::compass(at, aim))
            ),
            Some(at),
        ),
        Event::RaidLeft {
            from,
            survivors,
            loot,
        } => (
            Kind::RaidLeft,
            format!(
                "The raiders from {} left: {survivors} survived, carrying goods worth {loot}",
                town(from)
            ),
            None,
        ),
        Event::RulerSucceeded { faction, old, new } if world.people().get(old).alive() => (
            Kind::RulerDead,
            format!(
                "{} won the rule of {} from {}",
                world.people().get(new).name(),
                world.world_map().factions[usize::from(faction)].name,
                world.people().get(old).name()
            ),
            None,
        ),
        Event::RulerSucceeded { faction, old, new } => (
            Kind::RulerDead,
            format!(
                "{} died; {} rules {}",
                world.people().get(old).name(),
                world.people().get(new).name(),
                world.world_map().factions[usize::from(faction)].name
            ),
            None,
        ),
        Event::DigStruckWater { at } => (
            Kind::StruckWater,
            "Digging struck water and stopped".to_owned(),
            Some(at),
        ),
        Event::CavernBroken { at, .. } => (
            Kind::Cavern,
            "Our miners broke into a cavern".to_owned(),
            Some(at),
        ),
        Event::WorldNews { entry } => {
            let entries = world.people().history.entries();
            let names = crate::legends::names_of_world(world);
            let said = sim::plain(&entries.get(entry as usize)?.sentence(&names));
            (Kind::Afar, said, None)
        }
        Event::BookLost { book, reason, at } => (
            Kind::BookLost,
            format!(
                "{} lost to {}",
                world.people().lore.books[book as usize].title,
                reason.name()
            ),
            Some(at),
        ),
        Event::FireStarted { at } => (Kind::FireStarted, "Fire started".to_owned(), Some(at)),
        Event::GiantSeen { species, at } => (
            Kind::GiantSeen,
            format!("A {} is near", species.name()),
            Some(at),
        ),
        Event::BeastComes { at } => (Kind::BeastComes, "Beast comes".to_owned(), Some(at)),
        Event::ForgottenBeast { at } => {
            (Kind::ForgottenBeast, "Forgotten beast".to_owned(), Some(at))
        }
        Event::DeepStirs { at } => (
            Kind::StirsBelow,
            "Something stirs below".to_owned(),
            Some(at),
        ),
        _ => return None,
    })
}

type Said = (Kind, String, Option<Pos>, Option<Page>);

/// News from the magic events: artifacts, strange moods, the ring asked for.
fn magic_news(world: &World, e: &Event) -> Option<Said> {
    let who = |id: CitizenId| {
        let name = crate::pages::name_of(world, id);
        if name.is_empty() {
            "A craftsman".to_owned()
        } else {
            name
        }
    };
    let at_of = |id: CitizenId| world.citizens().get(id).map(|c| c.pos);
    let artifact = |i: u16| world.people().lore.artifacts[usize::from(i)].name.clone();
    let made_of = |i: u16| {
        world.artifact_material(i).map_or(String::new(), |m| {
            format!(" of {}", crate::render::made_of(m))
        })
    };
    Some(match *e {
        Event::OwnBookWritten { citizen, book, at } => (
            Kind::BookWritten,
            format!(
                "{} wrote {}",
                who(citizen),
                world.people().lore.books[book as usize].title
            ),
            Some(at),
            Some(Page::Subject(Subject::Book(book))),
        ),
        Event::InspirationStruck { citizen } => (
            Kind::Inspired,
            format!(
                "{} is in a strange mood and asks for the finest material in store",
                who(citizen)
            ),
            at_of(citizen),
            Some(Page::Citizen(citizen)),
        ),
        Event::InspirationPassed {
            citizen,
            artifact: Some(a),
        } => (
            Kind::Inspired,
            format!("{} made {}{}", who(citizen), artifact(a), made_of(a)),
            at_of(citizen),
            Some(Page::Subject(Subject::Artifact(a))),
        ),
        Event::InspirationPassed {
            citizen,
            artifact: None,
        } => (
            Kind::Inspired,
            format!("{}'s strange mood ended with nothing made", who(citizen)),
            at_of(citizen),
            Some(Page::Citizen(citizen)),
        ),
        Event::ArtifactArrived {
            artifact: a,
            at,
            how,
        } => {
            let how = match how {
                sim::Arrival::Gift => "as a gift",
                sim::Arrival::Trade => "in a trade",
                sim::Arrival::Loot => "in a raider's pack",
                sim::Arrival::Ruin => "from a ruin",
            };
            (
                Kind::ArtifactCame,
                format!("{} came to the colony {how}", artifact(a)),
                Some(at),
                Some(Page::Subject(Subject::Artifact(a))),
            )
        }
        Event::RingDemanded { realm, .. } => (
            Kind::RingWanted,
            format!(
                "An envoy of {} asks for the First Star",
                realm_name(world, realm)
            ),
            None,
            Some(Page::Subject(Subject::Ring)),
        ),
        _ => return None,
    })
}

/// The curses, strain and ring now, and the news of what differs from
/// `before`.
fn magic_state(world: &World, before: Option<&MagicSeen>) -> (MagicSeen, Vec<Said>) {
    let empty = MagicSeen::default();
    let seen = before.unwrap_or(&empty);
    let mut now = MagicSeen::default();
    let mut out: Vec<Said> = Vec::new();
    let first_star = world.first_star();
    now.ring_here = first_star.item.is_some();
    now.wearer = first_star.wearer;
    now.keeper = first_star.wearer.filter(|&w| world.is_keeper(w));
    let ring = Some(Page::Subject(Subject::Ring));
    let mut tell = |kind: Kind, id: CitizenId, text: String, page: Option<Page>| {
        let at = world.citizens().get(id).map(|c| c.pos);
        out.push((kind, text, at, page));
    };
    for (id, c) in world.citizens().iter() {
        let name = crate::hud::citizen_name(world, c);
        let page = Some(Page::Citizen(id));
        if let Some(curse) = c.curse {
            now.cursed.insert(id);
            if !seen.cursed.contains(&id) {
                tell(
                    Kind::Cursed,
                    id,
                    format!("{name} bears the curse of a {}", curse.kind.name()),
                    page,
                );
            }
        }
        let level = c.strain.level;
        let high = level >= sim::TAINT_STRAIN
            || (seen.strained.contains(&id) && level >= sim::SAFE_STRAIN);
        if high {
            now.strained.insert(id);
            if !seen.strained.contains(&id) {
                tell(
                    Kind::StrainHigh,
                    id,
                    format!("{name} is strained to {level}"),
                    page,
                );
            }
        }
        if let Some(wish) = world.ring_wish(id) {
            now.wanters.insert(id);
            if !seen.wanters.contains(&id) {
                let how = match wish {
                    sim::RingWish::Longs => "longs for",
                    sim::RingWish::Covets => "covets",
                };
                tell(
                    Kind::RingWanted,
                    id,
                    format!("{name} {how} the First Star"),
                    page,
                );
            }
        }
    }
    if let Some(id) = now.wearer.filter(|&w| seen.wearer != Some(w)) {
        let name = crate::pages::name_of(world, id);
        tell(
            Kind::RingWorn,
            id,
            format!("{name} put on the First Star"),
            ring,
        );
    }
    if let Some(id) = now.keeper.filter(|&w| seen.keeper != Some(w)) {
        let name = crate::pages::name_of(world, id);
        tell(
            Kind::Keeper,
            id,
            format!("{name} is a Keeper of the First Star"),
            ring,
        );
    }
    if seen.ring_here && !now.ring_here {
        out.push((
            Kind::RingTaken,
            "The First Star was carried off".to_owned(),
            None,
            ring,
        ));
    } else if let Some(id) = seen.wearer.filter(|_| now.wearer.is_none()) {
        let name = crate::pages::name_of(world, id);
        let text = if name.is_empty() {
            "The First Star came off its wearer".to_owned()
        } else {
            format!("{name} took off the First Star")
        };
        out.push((Kind::RingTaken, text, None, ring));
    }
    (now, out)
}

fn citizens(n: usize) -> String {
    if n == 1 {
        "1 citizen".into()
    } else {
        format!("{n} citizens")
    }
}

pub fn died_of(cause: Death) -> &'static str {
    match cause {
        Death::Need(Need::Hunger) => "hunger",
        Death::Need(Need::Thirst) => "thirst",
        Death::Need(Need::Sleep) => "exhaustion",
        Death::OldAge => "old age",
        Death::Slain => "wounds from raiders",
        Death::Fire => "fire",
        Death::Bled => "blood loss",
        Death::Crushed => "being crushed",
        Death::Mauled => "a mauling",
        Death::Rotted => "rot",
        Death::Beaten => "a beating",
        Death::Strained => "ley strain",
        Death::Trapped => "a trap",
    }
}

fn state(need: Need, stage: Stage) -> &'static str {
    match (need, stage == Stage::Critical) {
        (Need::Hunger, true) => "starving",
        (Need::Hunger, false) => "hungry",
        (Need::Thirst, true) => "dying of thirst",
        (Need::Thirst, false) => "thirsty",
        (Need::Sleep, true) => "about to collapse",
        (Need::Sleep, false) => "exhausted",
    }
}

/// A piece of furniture in a word, for an alert.
fn piece_word(piece: sim::Furniture) -> &'static str {
    match piece {
        sim::Furniture::Bed => "bed",
        sim::Furniture::Chair => "chair",
        sim::Furniture::Table => "table",
        sim::Furniture::Coffin => "coffin",
        sim::Furniture::Statue => "statue",
        sim::Furniture::Chest => "chest",
        sim::Furniture::Wardrobe => "wardrobe",
        _ => "fixture",
    }
}

fn guild_name(labor: u8) -> String {
    format!(
        "{} guild",
        sim::trade(sim::LABORS[usize::from(labor)]).to_lowercase()
    )
}

pub(crate) fn war_begun_words(world: &World, faction: sim::FactionId) -> String {
    let realm = realm_name(world, faction);
    match world.war_words(faction) {
        Some(why) => format!("The {realm} went to war with the colony {why}"),
        None => format!("The {realm} went to war with the colony"),
    }
}

fn realm_name(world: &World, faction: sim::FactionId) -> &str {
    &world.world_map().factions[usize::from(faction)].name
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Command, Labors, Map, Rng, material};

    const Z: i32 = 10;

    #[test]
    fn the_news_of_an_own_book_names_writer_and_title_and_opens_it() {
        let mut w = world(1);
        let (citizen, c) = w.citizens().iter().next().unwrap();
        let at = c.pos;
        let (medium, folk) = (sim::Medium::Codex, sim::Folk::Men);
        w.write_book(at, "My Life".into(), None, medium, folk, Vec::new());
        let book = 0;
        let (kind, text, place, page) =
            magic_news(&w, &Event::OwnBookWritten { citizen, book, at }).unwrap();
        assert_eq!(kind, Kind::BookWritten);
        assert!(text.ends_with(" wrote My Life"), "{text}");
        assert_eq!(place, Some(at));
        let date = String::new();
        let unit = None;
        let line = crate::log_block(&Entry {
            date,
            kind,
            text,
            at: place,
            page,
            unit,
        });
        let crate::ui::page::Block::Line(cells) = line else {
            panic!("one line");
        };
        assert_eq!(cells[1].action, Some(Action::OpenBook(book)));
    }

    fn world(citizens: i32) -> World {
        world_on(Map::layered(1, 1, 1, Z, &mut Rng::new(1)), citizens)
    }

    fn world_on(map: Map, citizens: i32) -> World {
        let mut w = World::new(map);
        w.set_migration(false);
        for x in 0..citizens {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(4 + x, 8, Z),
            });
        }
        w.apply_pending();
        w
    }

    fn run(w: &mut World, watch: &mut Watch, ticks: u64) {
        for _ in 0..ticks {
            w.step();
            watch.observe(w);
        }
    }

    fn texts(alerts: &[Alert]) -> Vec<&str> {
        alerts.iter().map(|a| a.text.as_str()).collect()
    }

    fn supply(w: &mut World, at: Pos, material: sim::MaterialId, amount: u16) {
        w.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
        w.apply_pending();
    }

    #[test]
    fn a_well_supplied_busy_colony_has_no_alerts() {
        let mut map = Map::layered(1, 1, 1, Z, &mut Rng::new(1));
        map.set(
            Pos::new(12, 2, Z),
            sim::Tile::new(material::WATER, sim::Shape::Liquid).with_revealed(true),
        );
        let mut w = world_on(map, 2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 40);
        supply(&mut w, Pos::new(1, 3, Z), material::DRINK, 40);
        // The policy alerts want beds for the colony's plan and water in
        // reach, so a well supplied colony has both.
        for x in 0..8 {
            w.submit(Command::PlaceFurniture {
                area: sim::Area::single(Pos::new(8 + x, 12, Z)),
                furniture: sim::Furniture::Bed,
            });
        }
        w.submit(Command::SetZone {
            area: sim::Area::new(Pos::new(8, 12, Z), Pos::new(15, 12, Z)),
            zone: Some(sim::ZoneKind::Dormitory),
        });
        w.apply_pending();
        let mut watch = Watch::default();
        run(&mut w, &mut watch, IDLE_AFTER - 10);
        assert_eq!(texts(&watch.alerts(&w)), Vec::<&str>::new());
    }

    #[test]
    fn a_need_the_auto_fort_handles_says_auto_and_leaves_the_stack() {
        let mut w = world(2);
        let mut watch = Watch::default();
        run(&mut w, &mut watch, 1);
        let beds = |a: &[Alert]| a.iter().find(|a| a.kind == Kind::NoBeds).cloned();
        let before = beds(&watch.alerts(&w)).expect("a beds alert");
        assert!(!before.auto && before.fix.is_some());
        assert!(beds(&watch.stacked(&w)).is_some());
        w.submit(Command::SetAutoLevel {
            part: sim::AutoPart::Layout,
            level: AUTO_TAKES_OVER,
        });
        run(&mut w, &mut watch, planner::REFRESH_TICKS);
        let after = beds(&watch.alerts(&w)).expect("still listed");
        assert!(after.auto && after.fix.is_none() && !after.urgent);
        assert_eq!(after.text, format!("{} (auto)", before.text));
        assert!(beds(&watch.stacked(&w)).is_none());
    }

    #[test]
    fn cleared_news_leaves_the_stack_and_stays_in_the_log() {
        let w = storied();
        let at = Pos::new(4, 4, Z);
        let mut watch = Watch::default();
        watch.note(&w, &[Event::FireStarted { at }, Event::FireStarted { at }]);
        let fires = |watch: &Watch| -> Vec<Mark> {
            let all = watch.stacked(&w).into_iter();
            all.filter(|a| a.kind == Kind::FireStarted)
                .map(|a| a.mark())
                .collect()
        };
        let both = fires(&watch);
        assert_eq!(both.len(), 2);
        watch.clear(both[0]);
        assert_eq!(fires(&watch), [both[1]], "only the one cleared");
        assert_eq!(watch.log().count(), 2);
        watch.note(&w, &[Event::FireStarted { at }]);
        assert_eq!(fires(&watch).len(), 2, "new news shows");
    }

    #[test]
    fn clearing_the_older_deaths_leaves_the_ones_listed() {
        let w = storied();
        let died = Event::CitizenDied {
            citizen: someone(&w),
            at: Pos::new(4, 4, Z),
            cause: Death::OldAge,
        };
        let mut watch = Watch::default();
        watch.note(&w, &vec![died; DEATHS_LISTED + 2]);
        let deaths = |watch: &Watch| -> Vec<Alert> {
            let all = watch.stacked(&w).into_iter();
            all.filter(|a| a.kind.is_death()).collect()
        };
        let before = deaths(&watch);
        assert_eq!(before.len(), DEATHS_LISTED + 1);
        watch.clear(before[DEATHS_LISTED].mark());
        assert_eq!(deaths(&watch), before[..DEATHS_LISTED]);
    }

    #[test]
    fn a_cleared_state_comes_back_when_it_gets_worse_or_begins_again() {
        let mut w = world(2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 40);
        let mut watch = Watch::default();
        let low = |w: &World, watch: &Watch, what: &str| {
            let all = watch.stacked(w).into_iter();
            all.filter(|a| a.kind == Kind::Supplies && a.text.starts_with(what))
                .map(|a| a.mark())
                .next()
        };
        run(&mut w, &mut watch, LOG_EVERY);
        watch.clear(low(&w, &watch, "Drink").expect("none left"));
        run(&mut w, &mut watch, LOG_EVERY);
        assert_eq!(low(&w, &watch, "Drink"), None, "still none left");
        supply(&mut w, Pos::new(1, 3, Z), material::DRINK, 40);
        run(&mut w, &mut watch, LOG_EVERY);
        assert_eq!(low(&w, &watch, "Drink"), None, "plenty");
        for x in 0..6 {
            w.submit(Command::SpawnCitizen {
                at: Pos::new(4 + x, 12, Z),
            });
        }
        w.apply_pending();
        run(&mut w, &mut watch, LOG_EVERY);
        assert!(low(&w, &watch, "Drink").is_some(), "low once more");

        let thirst = Need::Thirst.def();
        let mut w = world(1);
        let mut watch = Watch::default();
        let parched = |w: &World, watch: &Watch| {
            let all = watch.stacked(w).into_iter();
            all.filter(|a| a.kind == Kind::Needs && a.text.contains("thirst"))
                .map(|a| a.mark())
                .next()
        };
        run(&mut w, &mut watch, u64::from(thirst.urgent) + LOG_EVERY);
        watch.clear(parched(&w, &watch).expect("thirsty"));
        run(&mut w, &mut watch, LOG_EVERY);
        assert_eq!(parched(&w, &watch), None);
        run(
            &mut w,
            &mut watch,
            u64::from(thirst.critical - thirst.urgent),
        );
        assert!(parched(&w, &watch).is_some(), "dying of it");
    }

    #[test]
    fn a_seat_won_from_a_living_ruler_is_not_told_as_a_death() {
        let w = storied();
        let ruler = w.world_map().factions[0].ruler.expect("a ruler");
        let mut watch = Watch::default();
        watch.note(
            &w,
            &[Event::RulerSucceeded {
                faction: 0,
                old: ruler,
                new: ruler,
            }],
        );
        let said = watch.stacked(&w).remove(0).text;
        assert!(
            said.contains(" won the rule of ") && !said.contains("died"),
            "{said}"
        );
    }

    #[test]
    fn low_supplies_and_idle_citizens_are_flagged() {
        let mut w = world(2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 5);
        let mut watch = Watch::default();
        run(&mut w, &mut watch, IDLE_AFTER + 10);
        let shown = watch.alerts(&w);
        assert!(
            texts(&shown).contains(&"Food is running low: 5 left"),
            "{shown:?}"
        );
        assert!(
            texts(&shown).contains(&"Drink is running low: 0 left"),
            "{shown:?}"
        );
        assert!(
            texts(&shown).contains(&"2 citizens with nothing to do"),
            "{shown:?}"
        );
        let drink = shown.iter().find(|a| a.text.starts_with("Drink")).unwrap();
        assert!(drink.urgent);
    }

    #[test]
    fn working_citizens_are_not_idle() {
        let mut w = world(1);
        let citizen = w.citizens().iter().next().unwrap().0;
        w.submit(Command::SetLabors {
            citizen,
            labors: Labors::ALL,
        });
        // Spread past gathering reach, so each stone is a trip of its own.
        for y in [2, 6, 10] {
            for x in [0, 4, 8, 12] {
                supply(&mut w, Pos::new(x, y, Z), material::STONE, 1);
            }
        }
        w.submit(Command::SetStockpile {
            area: sim::Area::new(Pos::new(0, 14, Z), Pos::new(15, 15, Z)),
            on: true,
        });
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 40);
        supply(&mut w, Pos::new(1, 7, Z), material::DRINK, 40);
        let mut watch = Watch::default();
        // Long enough that the moments between hauls add up past the limit.
        run(&mut w, &mut watch, IDLE_AFTER * 3 - sim::ASSIGN_PERIOD);
        // A pass apart, a hauler is idle for a moment between trips.
        let mut busy = false;
        for _ in 0..sim::ASSIGN_PERIOD {
            run(&mut w, &mut watch, 1);
            busy |= !w.citizens().iter().next().unwrap().1.idle();
        }
        assert!(busy, "ran out of work");
        assert!(
            !texts(&watch.alerts(&w))
                .iter()
                .any(|t| t.contains("nothing to do")),
            "{:?}",
            watch.alerts(&w)
        );
    }

    #[test]
    fn thirst_rises_to_an_alert_then_a_death_that_fades() {
        let mut w = world(2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 40);
        let mut watch = Watch::default();
        let thirst = Need::Thirst.def();
        run(&mut w, &mut watch, u64::from(thirst.critical) + 10);
        let shown = watch.alerts(&w);
        let dying = shown.iter().find(|a| a.text.ends_with("dying of thirst"));
        assert!(
            dying.is_some_and(|a| a.urgent && a.at.is_some()),
            "{shown:?}"
        );

        w.submit(Command::SpawnCitizen {
            at: Pos::new(12, 12, Z),
        });
        w.apply_pending();
        // Stop before the third citizen, who came later, dies of thirst too.
        run(
            &mut w,
            &mut watch,
            u64::from(thirst.limit - thirst.critical) - 200,
        );
        let deaths = |watch: &Watch, w: &World| {
            watch
                .alerts(w)
                .iter()
                .filter(|a| a.text.starts_with("Died of "))
                .count()
        };
        // The one dying of thirst breaks and may bleed the other to death.
        let first = watch
            .alerts(&w)
            .iter()
            .filter(|a| a.text == "Died of thirst")
            .count();
        assert_eq!(first, 1, "{:?}", watch.alerts(&w));
        assert!((1..=2).contains(&deaths(&watch, &w)));
        // Water for the one left, so the colony lives to show the fading.
        supply(&mut w, Pos::new(1, 3, Z), material::DRINK, 40);
        run(&mut w, &mut watch, DEATH_SHOWN);
        assert!(!w.lost(), "someone is left");
        assert_eq!(deaths(&watch, &w), 0);
        assert_eq!(died_of(Death::OldAge), "old age");
        assert_eq!(died_of(Death::Need(Need::Sleep)), "exhaustion");
        assert_eq!(died_of(Death::Beaten), "a beating");
        assert_eq!(died_of(Death::Strained), "ley strain");
        assert_eq!(died_of(Death::Trapped), "a trap");
    }

    #[test]
    fn a_lost_child_is_spirited_away_and_idle_children_raise_nothing() {
        let mut w = world(1);
        w.set_people(sim::Register::lineage(3, 6));
        let reg = w.people();
        let child = reg
            .living()
            .into_iter()
            .find(|&id| (3..sim::Folk::Men.adult_age()).contains(&reg.get(id).age(reg.year)))
            .unwrap();
        w.submit(Command::SpawnPerson {
            at: Pos::new(10, 10, Z),
            person: child,
        });
        w.apply_pending();
        let mut watch = Watch::default();
        run(&mut w, &mut watch, IDLE_AFTER + 10);
        let idle = format!("{} with nothing to do", citizens(1));
        assert!(texts(&watch.alerts(&w)).contains(&idle.as_str()));
        let thirst = Need::Thirst.def();
        run(
            &mut w,
            &mut watch,
            u64::from(thirst.limit) - IDLE_AFTER - 500,
        );
        // Someone left alive, so the colony is not lost.
        w.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, Z),
        });
        run(&mut w, &mut watch, 600);
        let shown = watch.alerts(&w);
        assert_eq!(
            texts(&shown).iter().filter(|t| **t == SPIRITED).count(),
            1,
            "{shown:?}"
        );
        assert_eq!(
            texts(&shown)
                .iter()
                .filter(|t| **t == "Died of thirst")
                .count(),
            1
        );
    }

    /// A world with towns and rulers, so raid and ruler news can be worded.
    fn storied() -> World {
        let atlas = sim::Atlas::generate(5, 65);
        let mut w = world(1);
        w.set_world_map(sim::WorldMap::new(&atlas, (30, 30)));
        w.set_people(atlas.people.clone());
        w
    }

    fn someone(w: &World) -> CitizenId {
        w.citizens().iter().next().unwrap().0
    }

    fn one_of_each(w: &World) -> Vec<(Kind, Event)> {
        let at = Pos::new(5, 5, Z);
        let ruler = w.world_map().factions[0].ruler.unwrap();
        vec![
            (
                Kind::RaidSeen,
                Event::RaidSeen {
                    party: 0,
                    from: 0,
                    count: 4,
                    days: 2,
                },
            ),
            (
                Kind::RaidersOnMap,
                Event::RaidArrived {
                    from: 0,
                    at,
                    count: 4,
                },
            ),
            (
                Kind::RaidLeft,
                Event::RaidLeft {
                    from: 0,
                    survivors: 3,
                    loot: 9,
                },
            ),
            (
                Kind::RulerDead,
                Event::RulerSucceeded {
                    faction: 0,
                    old: ruler,
                    new: ruler,
                },
            ),
            (
                Kind::CitizenLost,
                Event::CitizenDied {
                    citizen: someone(w),
                    at,
                    cause: Death::Crushed,
                },
            ),
            (
                Kind::CitizenLost,
                Event::CitizenDied {
                    citizen: someone(w),
                    at,
                    cause: Death::Slain,
                },
            ),
            (Kind::FireStarted, Event::FireStarted { at }),
            (
                Kind::Siege,
                Event::SiegePlan {
                    from: 0,
                    way: sim::Way::Dig,
                    at,
                    aim: Pos::new(9, 9, Z),
                },
            ),
            (Kind::BeastComes, Event::BeastComes { at }),
            (Kind::ForgottenBeast, Event::ForgottenBeast { at }),
            (Kind::StirsBelow, Event::DeepStirs { at }),
        ]
    }

    #[test]
    fn urgent_kinds_pause_by_default_only_for_raids_seen_raiders_and_a_dead_ruler() {
        let w = storied();
        for (kind, event) in one_of_each(&w) {
            let mut watch = Watch::default();
            watch.note(&w, &[event]);
            let want = matches!(kind, Kind::RaidSeen | Kind::RaidersOnMap | Kind::RulerDead);
            assert_eq!(watch.take_pause(), want.then_some(kind), "{kind:?}");
            assert_eq!(watch.take_pause(), None, "asked once");
        }
    }

    #[test]
    fn a_great_monster_coming_opens_its_page_and_pauses_whatever_the_setting() {
        let mut w = storied();
        let at = Pos::new(4, 4, Z);
        let id = w.put_beast_for_tests(at);
        for (kind, event) in [
            (Kind::BeastComes, Event::BeastComes { at }),
            (Kind::ForgottenBeast, Event::ForgottenBeast { at }),
            (Kind::StirsBelow, Event::DeepStirs { at }),
        ] {
            let mut watch = Watch::default();
            assert!(
                !watch.settings().pauses(kind),
                "{kind:?} does not pause by setting"
            );
            watch.note(&w, &[event]);
            let arrival = watch.take_arrival().expect("the page opens");
            assert_eq!(arrival.kind, kind);
            assert!(
                matches!(arrival.great, crate::beastlore::Great::Lore(_)),
                "{id}"
            );
            assert!(arrival.witness.is_some(), "the nearest citizen saw it");
            assert_eq!(watch.take_arrival(), None, "asked once");
            assert_eq!(
                watch.take_pause(),
                None,
                "the setting is not what pauses it"
            );
        }
    }

    #[test]
    fn ordinary_news_and_beasts_far_from_any_monster_open_no_page() {
        let w = storied();
        let mut watch = Watch::default();
        watch.note(
            &w,
            &[Event::BeastComes {
                at: Pos::new(4, 4, Z),
            }],
        );
        assert_eq!(watch.take_arrival(), None, "no monster stands there");
        let id = someone(&w);
        let died = Event::CitizenDied {
            citizen: id,
            at: Pos::new(1, 1, Z),
            cause: Death::OldAge,
        };
        watch.note(&w, &[died]);
        assert_eq!(watch.take_arrival(), None);
    }

    #[test]
    fn each_pause_setting_flips_its_kind_and_nothing_else() {
        let w = storied();
        for (kind, event) in one_of_each(&w) {
            let mut watch = Watch::default();
            let before = watch.settings().pauses(kind);
            watch.settings_mut().toggle_pause(kind);
            assert_eq!(watch.settings().pauses(kind), !before, "{kind:?}");
            for other in Kind::ALL.into_iter().filter(|&k| k != kind) {
                assert_eq!(
                    watch.settings().pauses(other),
                    Settings::default().pauses(other),
                    "{kind:?} moved {other:?}"
                );
            }
            watch.note(&w, &[event]);
            assert_eq!(watch.take_pause().is_some(), !before, "{kind:?}");
        }
    }

    #[test]
    fn ordinary_news_never_pauses_and_has_no_pause_setting() {
        let w = storied();
        let mut watch = Watch::default();
        watch.settings_mut().toggle_pause(Kind::Death);
        watch.settings_mut().toggle_pause(Kind::Idle);
        assert!(!watch.settings().pauses(Kind::Death));
        assert!(!watch.settings().pauses(Kind::Idle));
        let died = Event::CitizenDied {
            citizen: someone(&w),
            at: Pos::new(1, 1, Z),
            cause: Death::OldAge,
        };
        watch.note(&w, &[died]);
        assert_eq!(watch.take_pause(), None);
    }

    #[test]
    fn a_citizen_lost_looks_like_any_death_but_keeps_its_pause_setting_off() {
        let w = storied();
        assert!(!Kind::CitizenLost.urgent() && Kind::CitizenLost.can_pause());
        assert!(!Settings::default().pauses(Kind::CitizenLost));
        for cause in [
            Death::Crushed,
            Death::Slain,
            Death::Beaten,
            Death::Strained,
            Death::Trapped,
        ] {
            let mut watch = Watch::default();
            watch.note(
                &w,
                &[Event::CitizenDied {
                    citizen: someone(&w),
                    at: Pos::new(1, 1, Z),
                    cause,
                }],
            );
            let shown = watch.alerts(&w);
            let lost = shown.iter().find(|a| a.kind == Kind::CitizenLost).unwrap();
            assert!(!lost.loud(), "{cause:?}");
        }
    }

    #[test]
    fn urgent_news_is_loud_and_other_news_is_not() {
        let w = storied();
        let mut watch = Watch::default();
        let events: Vec<Event> = one_of_each(&w).into_iter().map(|e| e.1).collect();
        watch.note(&w, &events);
        watch.note(
            &w,
            &[Event::CitizenDied {
                citizen: someone(&w),
                at: Pos::new(1, 1, Z),
                cause: Death::OldAge,
            }],
        );
        let shown = watch.alerts(&w);
        for kind in Kind::ALL.into_iter().filter(|k| k.urgent()) {
            let found = shown.iter().find(|a| a.kind == kind);
            assert!(found.is_some_and(|a| a.loud()), "{kind:?} {shown:?}");
        }
        let old_age = shown.iter().find(|a| a.text == "Died of old age").unwrap();
        assert!(!old_age.loud() && old_age.urgent);
        let seen = shown.iter().find(|a| a.kind == Kind::RaidSeen).unwrap();
        assert_eq!(seen.at, None, "a raid seen has no place");
        let on_map = shown.iter().find(|a| a.kind == Kind::RaidersOnMap).unwrap();
        assert_eq!(on_map.at, Some(Pos::new(5, 5, Z)));
    }

    #[test]
    fn the_log_keeps_every_alert_in_order_with_its_date_and_filters_by_kind() {
        let mut w = storied();
        let mut watch = Watch::default();
        let events: Vec<(Kind, Event)> = one_of_each(&w);
        for (_, e) in &events {
            watch.note(&w, std::slice::from_ref(e));
        }
        run(&mut w, &mut watch, 1);
        let date = crate::hud::date_label(&w);
        let all: Vec<_> = watch.log().collect();
        assert_eq!(all.len(), events.len());
        assert!(all.iter().all(|e| e.date == date));
        let kinds: Vec<Kind> = all.iter().rev().map(|e| e.kind).collect();
        let want: Vec<Kind> = events.iter().map(|e| e.0).collect();
        assert_eq!(kinds, want, "oldest first when read backwards");

        watch.settings_mut().toggle_shown(Kind::CitizenLost);
        let shown: Vec<_> = watch.log().map(|e| e.kind).collect();
        assert_eq!(shown.len(), events.len() - 2);
        assert!(!shown.contains(&Kind::CitizenLost));
        watch.settings_mut().toggle_shown(Kind::CitizenLost);
        assert_eq!(watch.log().count(), events.len());
        for kind in Kind::ALL {
            watch.settings_mut().toggle_shown(kind);
        }
        assert_eq!(watch.log().count(), 0);
    }

    #[test]
    fn a_state_alert_is_logged_when_it_appears_not_every_look() {
        let mut w = world(2);
        supply(&mut w, Pos::new(1, 1, Z), material::FOOD, 5);
        let mut watch = Watch::default();
        run(&mut w, &mut watch, IDLE_AFTER + 40);
        let count = |watch: &Watch, kind| watch.log().filter(|e| e.kind == kind).count();
        assert_eq!(
            count(&watch, Kind::Supplies),
            2,
            "food and drink, once each"
        );
        assert_eq!(count(&watch, Kind::Idle), 1);
        let before = watch.log().count();
        run(&mut w, &mut watch, 50);
        assert_eq!(watch.log().count(), before);
    }

    #[test]
    fn settings_survive_a_save_and_a_bad_file_gives_the_defaults() {
        let dir = std::env::temp_dir().join(format!("rl-alerts-{}", std::process::id()));
        assert_eq!(Settings::load(&dir), Settings::default());
        let mut s = Settings::default();
        s.toggle_pause(Kind::FireStarted);
        s.toggle_pause(Kind::RaidSeen);
        s.toggle_shown(Kind::Idle);
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), s);
        let mut old = s.to_text();
        for (short, new) in [
            (1, Kind::NoWinterClothes),
            (2, Kind::BookWritten),
            (3, Kind::StruckWater),
        ] {
            let at = new as usize + "pause ".len();
            old = (old.lines())
                .map(|l| format!("{}{}\n", &l[..at], &l[at + 1..]))
                .collect();
            assert_eq!(Settings::from_text(&old), s, "a file {short} kinds short");
        }
        assert_eq!(
            Settings::from_text("pause 10\nnonsense"),
            Settings::default()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn there_are_forty_six_kinds_each_with_its_own_ascii_label_and_the_quiet_ones_never_pause() {
        assert_eq!(Kind::ALL.len(), 46);
        let mut labels: Vec<_> = Kind::ALL.iter().map(|k| k.label()).collect();
        assert!(labels.iter().all(|l| l.is_ascii() && !l.is_empty()));
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), 46, "labels are distinct");
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, i, "ALL is in declaration order");
        }
        for kind in [
            Kind::PostEmpty,
            Kind::Noble,
            Kind::Crime,
            Kind::Cavern,
            Kind::StruckWater,
            Kind::Afar,
        ] {
            assert!(!kind.urgent() && !kind.can_pause(), "{kind:?}");
        }
        for kind in [
            Kind::Inspired,
            Kind::ArtifactCame,
            Kind::StrainHigh,
            Kind::Cursed,
            Kind::RingWorn,
            Kind::RingTaken,
            Kind::RingWanted,
            Kind::Keeper,
        ] {
            assert!(!kind.urgent() && kind.can_pause(), "{kind:?}");
        }
    }

    fn kinds(watch: &Watch) -> Vec<Kind> {
        watch.log().map(|e| e.kind).collect()
    }

    #[test]
    fn the_first_look_at_the_ring_only_records_and_a_later_wearer_is_news() {
        let mut sim = crate::tests::world_sim();
        let w = &mut sim.world;
        let at = w.citizens().iter().next().map(|(_, c)| c.pos).unwrap();
        let mut watch = Watch::default();
        run(w, &mut watch, LOG_EVERY);
        assert!(!kinds(&watch).contains(&Kind::RingWorn));
        assert!(
            w.place_first_star(at).is_some(),
            "the colony can hold the ring"
        );
        run(w, &mut watch, LOG_EVERY);
        assert!(
            !kinds(&watch).iter().any(|k| k.magic()),
            "a ring appearing is not news by itself: {:?}",
            kinds(&watch)
        );
    }

    #[test]
    fn a_magic_kind_is_not_urgent_and_a_wearer_is_said_once() {
        for k in Kind::ALL.into_iter().filter(|k| k.magic()) {
            assert!(!k.urgent(), "{k:?}");
        }
        let mut sim = crate::tests::world_sim();
        let w = &mut sim.world;
        let (cid, at) = w.citizens().iter().next().map(|(i, c)| (i, c.pos)).unwrap();
        let mut watch = Watch::default();
        run(w, &mut watch, LOG_EVERY);
        w.place_first_star(at).unwrap();
        run(w, &mut watch, LOG_EVERY);
        w.submit(Command::PutOnRing { citizen: cid });
        run(w, &mut watch, LOG_EVERY);
        let worn = kinds(&watch)
            .iter()
            .filter(|k| **k == Kind::RingWorn)
            .count();
        assert_eq!(w.first_star().wearer, Some(cid), "the citizen put it on");
        assert_eq!(worn, 1, "one message for one wearer");
        run(w, &mut watch, 3 * LOG_EVERY);
        let again = kinds(&watch)
            .iter()
            .filter(|k| **k == Kind::RingWorn)
            .count();
        assert_eq!(again, 1, "no repeat while the wearer stays");
    }

    #[test]
    fn a_ring_already_worn_at_the_first_look_is_not_news() {
        let mut sim = crate::tests::world_sim();
        let w = &mut sim.world;
        let (cid, at) = w.citizens().iter().next().map(|(i, c)| (i, c.pos)).unwrap();
        w.place_first_star(at).unwrap();
        w.submit(Command::PutOnRing { citizen: cid });
        w.step();
        w.step();
        assert_eq!(w.first_star().wearer, Some(cid));
        let mut watch = Watch::default();
        run(w, &mut watch, LOG_EVERY);
        assert!(
            !kinds(&watch).contains(&Kind::RingWorn),
            "a loaded colony does not announce what it already had"
        );
    }
}
