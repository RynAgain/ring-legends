//! The history viewer: every record of the world's history as a plain
//! sentence, by year, with names that open a person, a town or a realm and
//! its own records (see 02, "How history reaches the player"). It is shown
//! from the title screen for a saved world and in play as a panel.
//!
//! The model (what rows a page has and what a click does) is plain data,
//! so it is tested without a window; the Bevy part only draws the rows.

use crate::scroll::{self, Bar, Scroll, reconcile};
use crate::{Screen, button_color, title};
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim::{
    Atlas, Entry, Happened, Holder, Home, Known, Mark as Deed, Names, Seg, SettlementId,
    SettlementKind, Step, Subject, Trace, World, WorldMap, life_of,
};

/// Records shown at once.
const PAGE: usize = 14;
/// Rows the wheel moves for each notch.
const WHEEL_ROWS: f32 = 3.0;
/// Screen height of a row, to turn trackpad pixels into rows.
const ROW_PX: f32 = 20.0;
/// Screen size of the map beside a place page.
const MAP_PANE: f32 = 320.0;
/// Names listed for a person's children before "and more".
const MOST_CHILDREN: usize = 10;
/// Longest search the box takes.
const MOST_QUERY: usize = 24;
/// Width of the search box, in characters.
const QUERY_WIDTH: usize = 24;

/// The kind of a record, which gives its line a colour and a toggle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    War,
    Rulers,
    Works,
    Beasts,
    Colony,
    Other,
}

impl Group {
    pub const ALL: [Group; 6] = [
        Group::War,
        Group::Rulers,
        Group::Works,
        Group::Beasts,
        Group::Colony,
        Group::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Group::War => "War",
            Group::Rulers => "Rulers",
            Group::Works => "Works",
            Group::Beasts => "Beasts",
            Group::Colony => "Colony",
            Group::Other => "Other",
        }
    }

    fn bit(self) -> u8 {
        1 << Group::ALL.iter().position(|&g| g == self).unwrap_or(0)
    }

    /// The text colour of the group; none keeps the default.
    pub fn color(self) -> Option<Color> {
        match self {
            Group::War => Some(Color::srgb(0.95, 0.42, 0.40)),
            Group::Rulers => Some(Color::srgb(0.95, 0.80, 0.35)),
            Group::Works => Some(Color::srgb(0.45, 0.65, 1.0)),
            Group::Beasts => Some(Color::srgb(0.78, 0.58, 0.95)),
            Group::Colony => Some(Color::srgb(0.50, 0.85, 0.50)),
            Group::Other => None,
        }
    }
}

/// The group each kind of record belongs to, kept here so the sim knows
/// nothing of colours.
pub fn group_of(what: &Happened) -> Group {
    match what {
        Happened::WarDeclared { .. }
        | Happened::WarFor { .. }
        | Happened::PeaceOver { .. }
        | Happened::Battle { .. }
        | Happened::SoughtDeath { .. }
        | Happened::SoughtBeast { .. }
        | Happened::DeniedDeath { .. }
        | Happened::PeaceMade { .. }
        | Happened::Ruined { .. }
        | Happened::AlertRaised
        | Happened::AlertReleased
        | Happened::RaidSeen { .. }
        | Happened::RaidArrived { .. }
        | Happened::RaidLeft { .. }
        | Happened::SneakSeen { .. }
        | Happened::ChildTaken { .. }
        | Happened::MissionDone { .. }
        | Happened::MissionFallen { .. } => Group::War,
        Happened::RingHeld { .. }
        | Happened::RingLost { .. }
        | Happened::RingWorn { .. }
        | Happened::RingRemoved { .. }
        | Happened::RingTaken { .. }
        | Happened::RingPassed { .. }
        | Happened::RingFell { .. }
        | Happened::BlessingLost { .. }
        | Happened::BlessingBack { .. }
        | Happened::RingSeized { .. }
        | Happened::RingStolen { .. }
        | Happened::RingRecovered { .. }
        | Happened::RingRumour { .. }
        | Happened::RingAnswered { .. }
        | Happened::LesserRingGiven { .. }
        | Happened::LesserRingPassed { .. }
        | Happened::LesserRingLost { .. }
        | Happened::LesserRingArrived { .. }
        | Happened::RingForged { .. }
        | Happened::RingHandedDown { .. }
        | Happened::RingWithoutHeir { .. }
        | Happened::RingTakenUp { .. }
        | Happened::RingLooted { .. }
        | Happened::RingCameHome { .. }
        | Happened::StarTaken { .. }
        | Happened::MasterNamed { .. }
        | Happened::OrderFounded { .. }
        | Happened::KeeperNamed { .. }
        | Happened::Crowned { .. }
        | Happened::Succeeded { .. }
        | Happened::Betrayal { .. } => Group::Rulers,
        Happened::ArtifactMade { .. }
        | Happened::ArtifactStolen { .. }
        | Happened::ArtifactLost { .. }
        | Happened::ArtifactPassed { .. }
        | Happened::ArtifactKept { .. }
        | Happened::ArtifactColony { .. }
        | Happened::MasterworkMade { .. }
        | Happened::BookWritten { .. }
        | Happened::BookCopied { .. }
        | Happened::TongueLearned { .. }
        | Happened::BookLost { .. }
        | Happened::PlaceLearned { .. } => Group::Works,
        Happened::BeastWoke { .. }
        | Happened::BeastRavaged { .. }
        | Happened::BeastFreed { .. }
        | Happened::CavernBroken { .. }
        | Happened::BeastSlain { .. }
        | Happened::DugTooDeep { .. }
        | Happened::HeroSlewDemon { .. } => Group::Beasts,
        Happened::Settled { .. }
        | Happened::Founded { .. }
        | Happened::CampFounded { .. }
        | Happened::Reclaimed { .. }
        | Happened::Moved { .. }
        | Happened::RoadBuilt { .. }
        | Happened::ColonyFounded { .. }
        | Happened::ColonyRose { .. }
        | Happened::ColonyAssault { .. }
        | Happened::ColonyExile { .. }
        | Happened::ColonyRelease { .. }
        | Happened::ColonyBurial { .. }
        | Happened::ColonyCursed { .. }
        | Happened::ColonyCurseLifted { .. }
        | Happened::ColonyThrall { .. }
        | Happened::TreatySigned { .. }
        | Happened::TreatyEnded { .. }
        | Happened::ColonyHostile { .. }
        | Happened::ColonyPeace { .. }
        | Happened::ColonyWar { .. }
        | Happened::ColonyWarFor { .. }
        | Happened::WarTribute { .. }
        | Happened::WarLapsed { .. }
        | Happened::ReliefCame { .. } => Group::Colony,
        Happened::Died { .. } => Group::Other,
    }
}

const LINK_COLOR: Color = Color::srgb(0.60, 0.95, 0.95);
const OFF_COLOR: Color = Color::srgb(0.45, 0.45, 0.50);

/// The text colour a cell is drawn in; none keeps the default.
pub fn tint(look: Look) -> Option<Color> {
    match look {
        Look::Event(g) => g.color(),
        Look::Link => Some(LINK_COLOR),
        Look::Chip(g, true) => g.color(),
        Look::Chip(_, false) => Some(OFF_COLOR),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    /// Every record, oldest first.
    Years,
    Realms,
    Places,
    Beasts,
    /// One person's, town's or realm's own records.
    Of(Subject),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Opens a page on top of this one.
    Go(Page),
    /// Starts over from one of the lists.
    Top(Page),
    Back,
    Earlier,
    Later,
    Latest,
    /// Focuses the search box.
    Focus,
    /// Empties the search.
    Clear,
    /// Shows or hides one kind of record.
    Toggle(Group),
    /// Leaves the viewer; the screen or panel it is in handles this.
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Plain,
    Heading,
    /// A name that opens a page.
    Link,
    Button,
    /// Words of a record of this kind.
    Event(Group),
    /// A kind toggle, and whether the kind is shown.
    Chip(Group, bool),
    /// The search box, and whether it has the keys.
    Field(bool),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cell {
    pub text: String,
    pub act: Option<Act>,
    pub look: Look,
}

impl Cell {
    /// The text as drawn after other cells: a space apart, except before
    /// a comma or full stop.
    pub fn spaced(&self, first: bool) -> String {
        if first || self.text.starts_with([',', '.', ';', ':']) {
            self.text.clone()
        } else {
            format!(" {}", self.text)
        }
    }
}

pub type Row = Vec<Cell>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Frame {
    page: Page,
    scroll: usize,
}

/// Where the reader is: the pages opened so far and how far down each is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    frames: Vec<Frame>,
    /// What the search box holds.
    query: String,
    /// Whether typing goes to the search box.
    focused: bool,
    /// Bits of the kinds hidden from the years.
    hidden: u8,
}

impl Default for State {
    fn default() -> State {
        State {
            frames: vec![Frame {
                page: Page::Years,
                scroll: 0,
            }],
            query: String::new(),
            focused: false,
            hidden: 0,
        }
    }
}

impl State {
    pub fn page(&self) -> Page {
        self.here().page
    }

    fn here(&self) -> &Frame {
        self.frames.last().expect("a page is always open")
    }

    /// Whether Back has a page to return to, rather than leaving.
    pub fn can_back(&self) -> bool {
        self.frames.len() > 1
    }

    /// Returns to the page before this one, if there is one.
    pub fn step_back(&mut self) {
        if self.can_back() {
            self.frames.pop();
        }
    }

    /// Carries out a click or key. `Close` is left to the caller.
    pub fn apply(&mut self, act: Act, names: &Names, colony: bool) {
        let top = |page| Frame { page, scroll: 0 };
        if act != Act::Focus {
            self.focused = false;
        }
        match act {
            Act::Go(page) if page != self.page() => {
                self.clear_search();
                self.frames.push(top(page));
            }
            Act::Top(page) => {
                self.clear_search();
                self.frames = vec![top(page)];
            }
            Act::Back if self.frames.len() > 1 => {
                self.clear_search();
                self.frames.pop();
            }
            Act::Focus => self.focused = true,
            Act::Clear => self.clear_search(),
            Act::Toggle(group) => {
                self.hidden ^= group.bit();
                self.scroll_to_top();
            }
            Act::Earlier => self.scroll_by(-(PAGE as i32), names, colony),
            Act::Later => self.scroll_by(PAGE as i32, names, colony),
            Act::Latest => self.scroll_by(i32::MAX, names, colony),
            Act::Go(_) | Act::Back | Act::Close => {}
        }
    }

    fn scroll_by(&mut self, rows: i32, names: &Names, colony: bool) {
        let now = (self.scroll() as i64 + i64::from(rows)).max(0);
        self.scroll_to(now as usize, names, colony);
    }

    /// The row the list starts at.
    pub fn scroll(&self) -> usize {
        self.here().scroll
    }

    /// How many rows the list has and how many show at once.
    pub fn extent(&self, names: &Names, colony: bool) -> (usize, usize) {
        (
            body(
                self.page(),
                names,
                &Known::of(names, colony),
                &self.filter(),
            )
            .len(),
            PAGE,
        )
    }

    pub fn scroll_to(&mut self, row: usize, names: &Names, colony: bool) {
        let most = body(
            self.page(),
            names,
            &Known::of(names, colony),
            &self.filter(),
        )
        .len()
        .saturating_sub(PAGE);
        self.frames
            .last_mut()
            .expect("a page is always open")
            .scroll = row.min(most);
    }

    /// Whether typing goes to the search box.
    pub fn typing(&self) -> bool {
        self.focused
    }

    /// Whether there is a search to empty.
    pub fn searching(&self) -> bool {
        self.focused || !self.query.is_empty()
    }

    /// Takes the keys from the search box.
    pub fn blur(&mut self) {
        self.focused = false;
    }

    /// Empties the search and lets go of the keys.
    pub fn clear_search(&mut self) {
        self.query.clear();
        self.focused = false;
        self.scroll_to_top();
    }

    fn scroll_to_top(&mut self) {
        self.frames
            .last_mut()
            .expect("a page is always open")
            .scroll = 0;
    }

    /// A key typed into the search box: Enter lets go, Escape empties it.
    pub fn type_key(&mut self, key: &KeyboardInput) {
        if key.state != ButtonState::Pressed {
            return;
        }
        match &key.logical_key {
            Key::Enter => self.focused = false,
            Key::Escape => self.clear_search(),
            Key::Backspace => {
                self.query.pop();
                self.scroll_to_top();
            }
            _ => {
                for c in key.text.iter().flat_map(|t| t.chars()) {
                    if (c.is_ascii_graphic() || c == ' ') && self.query.len() < MOST_QUERY {
                        self.query.push(c);
                    }
                }
                self.scroll_to_top();
            }
        }
    }

    fn filter(&self) -> Filter {
        Filter {
            query: self.query.to_ascii_lowercase(),
            hidden: if self.page() == Page::Years {
                self.hidden
            } else {
                0
            },
        }
    }

    fn search_row(&self) -> Row {
        let cursor = if self.focused { "_" } else { "" };
        vec![
            plain("Search:"),
            Cell {
                text: format!("{:<QUERY_WIDTH$}", format!("{}{cursor}", self.query)),
                act: Some(Act::Focus),
                look: Look::Field(self.focused),
            },
            button("Clear", Act::Clear),
        ]
    }

    /// The kind toggles, which are also the colour key.
    fn chip_row(&self) -> Row {
        let mut row = vec![plain("Kinds:")];
        row.extend(Group::ALL.iter().map(|&g| Cell {
            text: g.name().into(),
            act: Some(Act::Toggle(g)),
            look: Look::Chip(g, self.hidden & g.bit() == 0),
        }));
        row
    }

    /// The records on screen, in order; none on a page that lists realms,
    /// places or beasts.
    pub fn records<'a>(&self, names: &'a Names, colony: bool) -> Vec<&'a Entry> {
        let known = Known::of(names, colony);
        let list = body(self.page(), names, &known, &self.filter());
        let from = self.here().scroll.min(list.len().saturating_sub(PAGE));
        let to = (from + PAGE).min(list.len());
        match list {
            List::Records(records) => records[from..to].to_vec(),
            List::Life(_, steps) => steps[from..to]
                .iter()
                .filter_map(|s| match s {
                    Step::Record(e) => Some(*e),
                    _ => None,
                })
                .collect(),
            List::Rows(_) => Vec::new(),
        }
    }

    /// Every row on screen: the buttons, the page's head, a screenful of
    /// its list and how far down that is.
    pub fn rows(&self, names: &Names, colony: bool) -> Vec<Row> {
        let page = self.page();
        let known = Known::of(names, colony);
        let mut rows = vec![controls(self.frames.len() > 1), self.search_row()];
        if page == Page::Years {
            rows.push(self.chip_row());
        }
        rows.extend(head(page, names, &known));
        let filter = self.filter();
        let list = body(page, names, &known, &filter);
        if list.len() == 0 && filter.active() {
            rows.push(vec![plain("No records match.")]);
        }
        let from = self.here().scroll.min(list.len().saturating_sub(PAGE));
        let to = (from + PAGE).min(list.len());
        rows.extend(list.window(names, from, to));
        if list.len() > PAGE {
            rows.push(foot(from, to, list.len()));
        }
        rows
    }
}

fn plain(text: impl Into<String>) -> Cell {
    Cell {
        text: text.into(),
        act: None,
        look: Look::Plain,
    }
}

fn heading(text: impl Into<String>) -> Row {
    vec![Cell {
        look: Look::Heading,
        ..plain(text)
    }]
}

fn button(text: &str, act: Act) -> Cell {
    Cell {
        text: text.into(),
        act: Some(act),
        look: Look::Button,
    }
}

fn link(text: impl Into<String>, to: Subject) -> Cell {
    Cell {
        text: text.into(),
        act: Some(Act::Go(Page::Of(to))),
        look: Look::Link,
    }
}

/// A new bar for a list drawn a window of rows at a time.
pub fn row_scroll() -> Scroll {
    Scroll::rows(Bar::rows(WHEEL_ROWS, ROW_PX))
}

/// Keeps the reader's place and its scrollbar the same: the bar moves
/// when dragged or wheeled, the reader when a button moves it. `last` is
/// the row they agreed on last time.
pub fn sync(scroll: &mut Scroll, state: &mut State, names: &Names, colony: bool, last: &mut usize) {
    let (total, visible) = state.extent(names, colony);
    scroll.bar.set_size(total as f32, visible as f32);
    let row = reconcile(scroll.bar.row(), state.scroll(), *last);
    state.scroll_to(row, names, colony);
    let row = state.scroll();
    if scroll.bar.row() != row {
        scroll.bar.move_to(row as f32);
    }
    *last = row;
}

pub fn names_of_world(world: &World) -> Names<'_> {
    let map = world.world_map();
    Names {
        people: world.people(),
        settlements: &map.settlements,
        factions: &map.factions,
        first_king: map.first_elven_king,
        length: map.history_years,
        history_seed: map.history_seed,
    }
}

pub fn names_of_atlas(atlas: &Atlas) -> Names<'_> {
    Names {
        people: &atlas.people,
        settlements: &atlas.settlements,
        factions: &atlas.factions,
        first_king: atlas.first_elven_king,
        length: atlas.years,
        history_seed: atlas.history_seed,
    }
}

fn controls(can_go_back: bool) -> Row {
    let mut row = vec![
        button("All years", Act::Top(Page::Years)),
        button("Realms", Act::Top(Page::Realms)),
        button("Places", Act::Top(Page::Places)),
        button("Beasts", Act::Top(Page::Beasts)),
    ];
    if can_go_back {
        row.push(button("Back", Act::Back));
    }
    row.push(button("Close", Act::Close));
    row
}

fn foot(from: usize, to: usize, all: usize) -> Row {
    vec![
        button("Earlier", Act::Earlier),
        button("Later", Act::Later),
        button("Latest", Act::Latest),
        plain(format!("{}-{} of {all}", from + 1, to)),
    ]
}

fn person_link(names: &Names, id: sim::PersonId) -> Cell {
    link(names.people.get(id).name(), Subject::Person(id))
}

fn place_link(names: &Names, id: SettlementId) -> Cell {
    link(
        names.settlements[usize::from(id)].name.clone(),
        Subject::Place(id),
    )
}

fn realm_link(names: &Names, id: sim::FactionId) -> Cell {
    link(
        names.factions[usize::from(id)].name.clone(),
        Subject::Realm(id),
    )
}

fn sentence_row(names: &Names, entry: &Entry) -> Row {
    let group = group_of(&entry.what);
    seg_row(entry.sentence(names), group)
}

/// The group a step of a life belongs to.
fn step_group(step: &Step) -> Group {
    match step {
        Step::Record(e) => group_of(&e.what),
        Step::Done(Trace {
            what: Deed::Fought { .. },
            ..
        }) => Group::War,
        _ => Group::Other,
    }
}

fn step_row(names: &Names, who: sim::PersonId, step: &Step) -> Row {
    seg_row(step.sentence(names, who), step_group(step))
}

fn seg_row(segs: Vec<Seg>, group: Group) -> Row {
    segs.into_iter()
        .map(|Seg { text, link: to }| match to {
            Some(to) => link(text, to),
            None => Cell {
                look: Look::Event(group),
                ..plain(text)
            },
        })
        .collect()
}

/// What the search and the kind toggles let through.
struct Filter {
    /// Lower case; empty keeps everything.
    query: String,
    hidden: u8,
}

impl Filter {
    fn active(&self) -> bool {
        !self.query.is_empty() || self.hidden != 0
    }

    fn has(&self, row: &Row) -> bool {
        self.query.is_empty() || text(row).to_ascii_lowercase().contains(&self.query)
    }

    fn keeps(&self, names: &Names, entry: &Entry) -> bool {
        self.hidden & group_of(&entry.what).bit() == 0
            && (self.query.is_empty() || self.has(&sentence_row(names, entry)))
    }

    fn keeps_step(&self, names: &Names, who: sim::PersonId, step: &Step) -> bool {
        self.hidden & step_group(step).bit() == 0
            && (self.query.is_empty() || self.has(&step_row(names, who, step)))
    }
}

/// The facts at the top of a page, before its list.
fn head(page: Page, names: &Names, known: &Known) -> Vec<Row> {
    match page {
        Page::Years if known.all => {
            let n = names.people.history.len();
            let mut rows = vec![
                heading(format!(
                    "History of the world: {n} records up to year {}",
                    names.people.year
                )),
                vec![plain(format!(
                    "Made from {} years of history, history seed {}",
                    names.length, names.history_seed
                ))],
            ];
            rows.extend(ring_holder_row(names));
            rows
        }
        Page::Years => {
            let entries = names.people.history.entries();
            let n = entries.iter().filter(|e| known.sees(e)).count();
            let mut rows = vec![heading(format!(
                "What the colony knows: {n} records up to year {}",
                names.people.year
            ))];
            if known.ring() {
                rows.extend(ring_holder_row(names));
            }
            rows
        }
        Page::Realms => vec![heading("Realms")],
        Page::Places => vec![heading("Places")],
        Page::Beasts => vec![heading("Beasts")],
        Page::Of(Subject::Beast(b)) if known.beast(b) => beast_head(names, b),
        Page::Of(Subject::Beast(b)) => unknown(names.people.lore.beasts[usize::from(b)].title()),
        Page::Of(Subject::Realm(f)) if known.realm(f) => realm_head(names, f),
        Page::Of(Subject::Realm(f)) => unknown(names.factions[usize::from(f)].name.clone()),
        Page::Of(Subject::Place(p)) if known.place(p) => place_head(names, known, p),
        Page::Of(Subject::Place(p)) => unknown(names.settlements[usize::from(p)].name.clone()),
        Page::Of(Subject::Person(p)) if known.person(p) => person_head(names, known, p),
        Page::Of(Subject::Person(p)) => unknown(names.people.get(p).name()),
        Page::Of(Subject::Artifact(a)) if known.artifact(a) => artifact_head(names, known, a),
        Page::Of(Subject::Artifact(a)) => {
            unknown(names.people.lore.artifacts[usize::from(a)].name.clone())
        }
        Page::Of(Subject::Ring) if known.ring() => ring_head(names),
        Page::Of(Subject::Ring) => unknown("The First Star".to_string()),
        Page::Of(Subject::LesserRing(r)) if lesser_ring_known(names, known, r) => {
            lesser_ring_head(names, r)
        }
        Page::Of(Subject::LesserRing(_)) => unknown("A ring".to_string()),
        Page::Of(Subject::Book(b)) => book_head(names, known, b),
        Page::Of(Subject::Colony) => vec![heading("The colony")],
    }
}

/// A name the colony has heard in passing and knows nothing more of.
fn unknown(name: String) -> Vec<Row> {
    vec![heading(name), vec![plain("Little is known of this.")]]
}

fn beast_link(names: &Names, id: u16) -> Cell {
    link(
        names.people.lore.beasts[usize::from(id)].title(),
        Subject::Beast(id),
    )
}

fn beast_head(names: &Names, id: u16) -> Vec<Row> {
    let b = &names.people.lore.beasts[usize::from(id)];
    let mut rows = vec![
        heading(b.title()),
        vec![plain(format!(
            "A {}, {} in year {} {} {}, {}. It has killed {}.",
            b.kind.def().name.to_lowercase(),
            if b.layer == 0 { "woke" } else { "was bound" },
            b.woke,
            if b.layer == 0 {
                "in the wilds near"
            } else {
                "in a cavern under"
            },
            b.lair.0,
            b.lair.1,
            b.kills
        ))],
    ];
    if let Some(brief) = crate::beastlore::brief_of_lore(names, id) {
        rows.extend(
            crate::beastlore::describe(names.history_seed, &brief, None)
                .into_iter()
                .map(|text| vec![plain(text)]),
        );
    }
    rows
}

fn artifact_link(names: &Names, id: u16) -> Cell {
    link(
        names.people.lore.artifacts[usize::from(id)].name.clone(),
        Subject::Artifact(id),
    )
}

/// Rows naming the great works that `pick` chooses, that are known.
fn artifact_rows(
    names: &Names,
    known: &Known,
    what: &str,
    pick: impl Fn(&sim::Artifact) -> bool,
) -> Option<Row> {
    let found: Vec<_> = (0..names.people.lore.artifacts.len() as u16)
        .filter(|&i| known.artifact(i) && pick(&names.people.lore.artifacts[usize::from(i)]))
        .collect();
    (!found.is_empty()).then(|| {
        let mut row = vec![plain(what)];
        row.extend(found.into_iter().map(|i| artifact_link(names, i)));
        row
    })
}

fn book_head(names: &Names, known: &Known, id: u32) -> Vec<Row> {
    let b = &names.people.lore.books[id as usize];
    let mut made = vec![plain(format!("A {}", b.medium.name()))];
    if let Some(author) = b.author {
        made.push(plain("written by"));
        made.push(person_link(names, author));
    }
    let n = b.contents.len();
    made.push(plain(format!(
        ", {n} {}.",
        if n == 1 { "entry" } else { "entries" }
    )));
    let mut rows = vec![heading(b.title.clone()), made];
    if let Some(from) = b.copy_of {
        let title = names.people.lore.books[from as usize].title.clone();
        rows.push(vec![plain("A copy of"), link(title, Subject::Book(from))]);
    }
    if b.destroyed {
        rows.push(vec![plain("Destroyed.")]);
    }
    let told = sim::own_words(names, b);
    rows.extend(told.into_iter().map(|(_, l)| seg_row(l, Group::Other)));
    let entries = names.people.history.entries();
    for what in &b.contents {
        if let sim::Knowledge::History(i) = *what
            && let Some(entry) = entries.get(i as usize).filter(|e| known.sees(e))
        {
            rows.push(sentence_row(names, entry));
        }
    }
    rows
}

/// "The First Star is held by X of Y", for the world page.
fn ring_holder_row(names: &Names) -> Option<Row> {
    let holder = names.people.ring?;
    let mut row = vec![link("The First Star", Subject::Ring)];
    row.push(plain(if names.people.ring_lost {
        "lay last with"
    } else {
        "is held by"
    }));
    row.push(person_link(names, holder));
    if let Some(f) = names.factions.iter().position(|f| f.ruler == Some(holder)) {
        row.push(plain("of the"));
        row.push(realm_link(names, f as sim::FactionId));
    }
    row.push(plain("."));
    Some(row)
}

/// The ring's page: who has it now. Every record about it follows.
pub(crate) fn ring_head(names: &Names) -> Vec<Row> {
    let mut rows = vec![heading(sim::FIRST_STAR_TITLE)];
    rows.push(vec![plain(
        "Anisylu is elvish for first star. Its brightness is the life and the divine \
         blessing of the elves. While an elven ruler holds it, no elf falls ill or dies of age.",
    )]);
    rows.push(match names.people.ring {
        Some(p) if names.people.ring_lost => {
            vec![plain("Lost with"), person_link(names, p), plain(".")]
        }
        Some(p) => vec![plain("Held by"), person_link(names, p), plain(".")],
        None => vec![plain("Held by no one.")],
    });
    rows
}

fn lesser_ring_known(names: &Names, known: &Known, id: u32) -> bool {
    names
        .people
        .rings
        .get(id as usize)
        .is_some_and(|r| known.person(r.made_for) || r.holder().is_some_and(|h| known.person(h)))
}

/// Rings have no names of their own: "the ring of fire made for X".
fn lesser_ring_name(names: &Names, ring: &sim::LesserRing) -> String {
    format!(
        "the ring of {} made for {}",
        ring.element.name(),
        names.people.get(ring.made_for).name()
    )
}

fn lesser_ring_head(names: &Names, id: u32) -> Vec<Row> {
    let ring = &names.people.rings[id as usize];
    let mut title = lesser_ring_name(names, ring);
    title.replace_range(..1, "T");
    let mut rows = vec![heading(title)];
    rows.push(vec![
        plain(format!("Made in year {} for", ring.made)),
        person_link(names, ring.made_for),
        plain("."),
    ]);
    let named: Vec<&str> = ring
        .magic
        .traits
        .into_iter()
        .flatten()
        .filter_map(|t| sim::TRAITS.get(usize::from(t.0)))
        .map(|t| t.name)
        .collect();
    if !named.is_empty() {
        rows.push(vec![plain(format!("A ring of {}.", named.join(" and ")))]);
    }
    rows.push(match ring.hands {
        sim::RingHands::Held(p) if !grown(names, p) => vec![
            plain("Kept for"),
            person_link(names, p),
            plain("until they are grown."),
        ],
        sim::RingHands::Held(p) => vec![plain("Held by"), person_link(names, p), plain(".")],
        sim::RingHands::Waiting { last, .. } => vec![
            plain("Held by no one since"),
            person_link(names, last),
            plain("was gone."),
        ],
        sim::RingHands::Colony(p) => vec![
            person_link(names, p),
            plain("brought it to the"),
            link("colony", Subject::Colony),
            plain("."),
        ],
    });
    if let Some(from) = ring.taken_from {
        rows.push(vec![
            plain("Taken in battle from the"),
            realm_link(names, from),
            plain("."),
        ]);
    }
    rows
}

fn grown(names: &Names, id: sim::PersonId) -> bool {
    names.people.get(id).stage(names.people.year) >= sim::LifeStage::Adult
}

/// The rings a person holds, and the one made for them if it has gone.
fn lesser_ring_rows(names: &Names, id: sim::PersonId) -> Vec<Row> {
    (0..)
        .zip(&names.people.rings)
        .filter_map(|(i, ring)| {
            let name = link(lesser_ring_name(names, ring), Subject::LesserRing(i));
            if ring.holder() == Some(id) && !grown(names, id) {
                Some(vec![plain("Kept for them:"), name])
            } else if ring.holder() == Some(id) {
                Some(vec![plain("Holds"), name])
            } else {
                (ring.made_for == id).then(|| vec![plain("Once had"), name])
            }
        })
        .collect()
}

fn artifact_head(names: &Names, known: &Known, id: u16) -> Vec<Row> {
    let a = &names.people.lore.artifacts[usize::from(id)];
    let mut rows = vec![heading(a.name.clone())];
    let mut made = vec![
        plain(format!(
            "A great {}, made in year {} by",
            a.work.name().to_lowercase(),
            a.made
        )),
        person_link(names, a.maker),
    ];
    let at = names
        .people
        .history
        .entries()
        .iter()
        .find_map(|e| match e.what {
            Happened::ArtifactMade { artifact, at, .. } if artifact == id => Some(at),
            _ => None,
        });
    if let Some(at) = at {
        made.push(plain("of"));
        made.push(place_link(names, at));
    }
    made.push(plain("."));
    rows.push(made);
    rows.push(match a.holder {
        Holder::Person(p) => vec![plain("Held by"), person_link(names, p), plain(".")],
        Holder::Place(p) => vec![plain("Kept in"), place_link(names, p), plain(".")],
        Holder::Lost => vec![plain("Lost.")],
        Holder::Colony => vec![plain("Kept by the colony.")],
    });
    rows.extend(trait_rows(id, a.work));
    rows.push(records_row(names, known, Subject::Artifact(id), "it"));
    rows
}

/// The traits of an artifact once it is a real item, and the ones more
/// legend can wake. Its traits are fixed by its index in the lore.
fn trait_rows(id: u16, work: sim::Work) -> Vec<Row> {
    let name = |t: &sim::TraitId| t.def().name;
    let now = sim::lore_magic(id, work, sim::LEGEND_START);
    let have: Vec<_> = now.traits.iter().flatten().collect();
    let mut rows = vec![vec![plain(if have.is_empty() {
        "Traits: none.".to_string()
    } else {
        format!(
            "Traits: {}.",
            have.iter().map(|t| name(t)).collect::<Vec<_>>().join(", ")
        )
    })]];
    let grown = sim::lore_magic(id, work, sim::MAX_POWER);
    let later: Vec<_> = grown
        .traits
        .iter()
        .flatten()
        .filter(|t| !now.traits.iter().flatten().any(|n| n.0 == t.0))
        .collect();
    if !later.is_empty() {
        rows.push(vec![plain(format!(
            "More legend could wake: {}.",
            later.iter().map(|t| name(t)).collect::<Vec<_>>().join(", ")
        ))]);
    }
    rows
}

/// How many of the records the reader can see are about `who`.
fn records_row(names: &Names, known: &Known, who: Subject, they: &str) -> Row {
    let n = names
        .people
        .history
        .about(who, |p| names.faction_of(p))
        .into_iter()
        .filter(|e| known.sees(e))
        .count();
    vec![plain(match n {
        0 => format!("No record tells of {they}."),
        1 => format!("One record tells of {they}."),
        n => format!("{n} records tell of {they}."),
    })]
}

fn realm_head(names: &Names, f: sim::FactionId) -> Vec<Row> {
    let faction = &names.factions[usize::from(f)];
    let mut rows = vec![heading(faction.name.clone())];
    rows.push(vec![plain(format!(
        "{} folk. Rulers follow by {}.",
        faction.folk.name(),
        faction.law.name()
    ))]);
    if let Some(mean) = sim::names::realm_meaning(faction.folk.tongue(), &faction.name) {
        rows.push(vec![plain(format!("The name means {mean}."))]);
    }
    if let Some(ruler) = faction.ruler {
        rows.push(vec![plain("Ruled by"), person_link(names, ruler)]);
    }
    for god in names
        .people
        .pantheon
        .iter()
        .filter(|g| g.folk == faction.folk)
    {
        rows.push(vec![plain(format!("God: {}", god.title()))]);
    }
    for art in names.people.arts.iter().filter(|a| a.folk == faction.folk) {
        rows.push(vec![plain(format!("Art: {}", art.title()))]);
    }
    let mut towns = vec![plain("Places:")];
    towns.extend(faction.towns.iter().map(|&t| place_link(names, t)));
    rows.push(towns);
    rows
}

fn place_head(names: &Names, known: &Known, p: SettlementId) -> Vec<Row> {
    let s = &names.settlements[usize::from(p)];
    let what = match s.kind {
        SettlementKind::Warren => "A warren",
        SettlementKind::Camp => "A camp",
        _ => "A town",
    };
    let mut rows = vec![heading(s.name.clone())];
    rows.push(vec![
        plain(format!("{what} of the")),
        realm_link(names, s.faction),
        plain(format!(
            ". {} living.",
            names.people.living_at(Home::Town(p))
        )),
    ]);
    let faction = &names.factions[usize::from(s.faction)];
    let tongue = faction.folk.tongue();
    if let Some(mean) = sim::names::meaning(tongue, sim::names::Role::Place, &s.name) {
        rows.push(vec![plain(format!("The name means {mean}."))]);
    }
    if faction.towns.first() == Some(&p)
        && let Some(ruler) = faction.ruler
    {
        rows.push(vec![
            plain("The seat of the realm, held by"),
            person_link(names, ruler),
        ]);
    }
    if let Some(ruin) = names.people.lore.ruins.iter().find(|r| r.place == p) {
        rows.push(vec![
            plain(format!(
                "In ruins since year {}, laid waste by the",
                ruin.since
            )),
            realm_link(names, ruin.by),
            plain("."),
        ]);
    }
    rows.extend(library_rows(names, p));
    let held = |a: &sim::Artifact| a.holder == Holder::Place(p);
    rows.extend(artifact_rows(names, known, "Keeps:", held));
    rows
}

/// The books a town keeps, each a link to its page.
fn library_rows(names: &Names, p: SettlementId) -> Vec<Row> {
    let lore = &names.people.lore;
    let books = lore.library_of(p);
    if books.is_empty() {
        return Vec::new();
    }
    let what = if lore.is_ruin(p) {
        "Ruined library:"
    } else {
        "Library:"
    };
    let mut rows = vec![vec![plain(what)]];
    for &id in books {
        let book = &lore.books[id as usize];
        let mut row = vec![link(book.title.clone(), Subject::Book(id))];
        if book.destroyed {
            row.push(plain("(rotted)"));
        }
        rows.push(row);
    }
    rows
}

fn person_head(names: &Names, known: &Known, id: sim::PersonId) -> Vec<Row> {
    let p = names.people.get(id);
    let man = if p.sex == sim::Sex::Male {
        "man"
    } else {
        "woman"
    };
    let mut rows = vec![heading(p.name())];
    let mut life = format!("A {} {man}", p.folk.name().to_lowercase());
    if p.demon {
        life = "A demon of ages past".into();
    }
    life.push_str(&format!(", born in year {}", p.born));
    match p.gone {
        Some((year, _)) => life.push_str(&format!(", gone in year {year}.")),
        None => life.push_str(&format!(", {} years old.", p.age(names.people.year))),
    }
    rows.push(vec![plain(life)]);
    if let Some(ears) = names.people.ears_words(id) {
        rows.push(vec![plain(format!("{ears}: given for a child."))]);
    }
    if let Some(mean) = p.name_meaning() {
        rows.push(vec![plain(format!("{mean}."))]);
    }
    rows.push(match p.home {
        Home::Town(t) => vec![plain("Lives in"), place_link(names, t)],
        Home::Colony => vec![plain("Lives in the"), link("colony", Subject::Colony)],
        Home::Road => vec![plain("On the road.")],
    });
    for (what, kin) in [
        ("Mother:", p.mother),
        ("Father:", p.father),
        ("Partner:", p.partner),
    ] {
        if let Some(kin) = kin {
            rows.push(vec![plain(what), person_link(names, kin)]);
        }
        if what == "Mother:"
            && let Some(sire) = names.people.born_of(id)
        {
            rows.push(vec![plain(format!("Born of {sire}."))]);
        }
    }
    let kids: Vec<_> = names.people.children(id).collect();
    if !kids.is_empty() {
        let mut row = vec![plain("Children:")];
        row.extend(
            kids.iter()
                .take(MOST_CHILDREN)
                .map(|&k| person_link(names, k)),
        );
        if kids.len() > MOST_CHILDREN {
            row.push(plain(format!("and {} more", kids.len() - MOST_CHILDREN)));
        }
        rows.push(row);
    }
    rows.extend(lesser_ring_rows(names, id));
    if names.people.is_master_wizard(id) {
        rows.push(vec![plain("A master wizard.")]);
    }
    if names.people.was_keeper(id) {
        rows.push(vec![
            plain("A Keeper of"),
            link("the First Star", Subject::Ring),
        ]);
    }
    for (f, faction) in names.factions.iter().enumerate() {
        if faction.ruler == Some(id) {
            rows.push(vec![
                plain("Rules the"),
                realm_link(names, f as sim::FactionId),
            ]);
        }
    }
    rows.extend(artifact_rows(names, known, "Made:", |a| a.maker == id));
    let held = |a: &sim::Artifact| a.holder == Holder::Person(id);
    rows.extend(artifact_rows(names, known, "Holds:", held));
    let steps = life_of(names, id)
        .iter()
        .filter(|s| s.seen_by(known))
        .count();
    rows.push(vec![plain(format!("{steps} entries tell of this life."))]);
    rows
}

/// The list under a page's head: records, or the realms and places. Only
/// the rows on screen are written out, since a world has hundreds of records.
enum List<'a> {
    Records(Vec<&'a Entry>),
    /// The steps of one person's life.
    Life(sim::PersonId, Vec<Step<'a>>),
    Rows(Vec<Row>),
}

impl List<'_> {
    fn len(&self) -> usize {
        match self {
            List::Records(r) => r.len(),
            List::Life(_, r) => r.len(),
            List::Rows(r) => r.len(),
        }
    }

    fn window(&self, names: &Names, from: usize, to: usize) -> Vec<Row> {
        match self {
            List::Records(r) => r[from..to].iter().map(|e| sentence_row(names, e)).collect(),
            List::Life(who, r) => r[from..to]
                .iter()
                .map(|s| step_row(names, *who, s))
                .collect(),
            List::Rows(r) => r[from..to].to_vec(),
        }
    }
}

fn body<'a>(page: Page, names: &'a Names, known: &Known, filter: &Filter) -> List<'a> {
    let list = unfiltered(page, names, known, filter);
    match list {
        List::Rows(mut rows) => {
            rows.retain(|r| filter.has(r));
            List::Rows(rows)
        }
        records => records,
    }
}

fn unfiltered<'a>(page: Page, names: &'a Names, known: &Known, filter: &Filter) -> List<'a> {
    let history = &names.people.history;
    match page {
        Page::Years => List::Records(
            history
                .entries()
                .iter()
                .filter(|e| known.sees(e) && filter.keeps(names, e))
                .collect(),
        ),
        Page::Of(Subject::Person(who)) if known.person(who) => {
            let mut life = life_of(names, who);
            life.retain(|s| s.seen_by(known) && filter.keeps_step(names, who, s));
            List::Life(who, life)
        }
        Page::Of(who) => {
            let mut about = history.about(who, |p| names.faction_of(p));
            about.retain(|e| known.sees(e) && filter.keeps(names, e));
            List::Records(about)
        }
        Page::Realms => List::Rows(
            names
                .factions
                .iter()
                .enumerate()
                .filter(|(f, _)| known.realm(*f as sim::FactionId))
                .map(|(f, faction)| {
                    let mut row = vec![realm_link(names, f as sim::FactionId)];
                    if let Some(ruler) = faction.ruler {
                        row.push(plain(", ruled by"));
                        row.push(person_link(names, ruler));
                    }
                    row
                })
                .collect(),
        ),
        Page::Beasts => List::Rows(
            (0..names.people.lore.beasts.len() as u16)
                .filter(|&b| known.beast(b))
                .map(|b| vec![beast_link(names, b)])
                .collect(),
        ),
        Page::Places => {
            let mut rows: Vec<Row> = (known.colony || names.people.history.colony_founded())
                .then(|| vec![link("The colony", Subject::Colony)])
                .into_iter()
                .collect();
            let shown = (0..names.settlements.len() as SettlementId).filter(|&p| known.place(p));
            rows.extend(shown.map(|p| {
                let s = &names.settlements[usize::from(p)];
                vec![
                    place_link(names, p),
                    plain(", of the"),
                    realm_link(names, s.faction),
                ]
            }));
            List::Rows(rows)
        }
    }
}

const RUIN_MARK: [u8; 3] = [255, 150, 0];
const PLACE_MARK: [u8; 3] = [255, 40, 40];

/// The colony's map of the world: land and water by the days to cross
/// them, one pixel a region.
pub fn travel_pixels(map: &WorldMap) -> Vec<u8> {
    let mut out = Vec::with_capacity((map.size * map.size * 4) as usize);
    for y in 0..map.size {
        for x in 0..map.size {
            let color: [u8; 3] = match map.crossing(x, y) {
                0 => [40, 70, 140],
                1 => [150, 190, 110],
                2 => [70, 140, 80],
                3 => [150, 130, 90],
                _ => [130, 130, 135],
            };
            out.extend(color);
            out.push(255);
        }
    }
    out
}

fn put(rgba: &mut [u8], size: u32, x: i64, y: i64, color: [u8; 3]) {
    if (0..i64::from(size)).contains(&x) && (0..i64::from(size)).contains(&y) {
        let at = (y as usize * size as usize + x as usize) * 4;
        rgba[at..at + 3].copy_from_slice(&color);
    }
}

/// How a region is marked on the map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// What the page is about: a red box.
    Here,
    /// A place a row on the page names: a yellow cross.
    Named,
    /// Where a side of a battle or war set out from: a white square.
    Origin,
    /// Where a battle was fought: a red cross.
    Field,
}

/// A line of battle on the map, from where a side came to where they met.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line {
    pub from: (u32, u32),
    pub to: (u32, u32),
}

/// A region the history map marks, as its map cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark {
    pub at: (u32, u32),
    pub spot: Spot,
}

const NAMED_MARK: [u8; 3] = [255, 230, 60];
const ORIGIN_MARK: [u8; 3] = [255, 255, 255];
const BATTLE_LINE: [u8; 3] = [230, 60, 200];

fn mark_place(names: &Names, p: SettlementId, spot: Spot) -> Mark {
    let s = &names.settlements[usize::from(p)];
    Mark {
        at: (s.x, s.y),
        spot,
    }
}

/// The regions to mark for `page`, given the `rows` on screen: where the
/// page's own subject is (a town, a person's home town, an artifact's
/// holder, a beast's lair, a realm's seat) and every known place the rows
/// link to. A region named both ways is marked as the subject.
pub fn regions_to_mark(page: Page, rows: &[Row], names: &Names, known: &Known) -> Vec<Mark> {
    let lore = &names.people.lore;
    let town = |home: Home| match home {
        Home::Town(t) => Some(t),
        _ => None,
    };
    let here: Vec<Mark> = match page {
        Page::Of(Subject::Place(p)) => vec![mark_place(names, p, Spot::Here)],
        Page::Of(Subject::Person(id)) => town(names.people.get(id).home)
            .map(|t| mark_place(names, t, Spot::Here))
            .into_iter()
            .collect(),
        Page::Of(Subject::Artifact(id)) => match lore.artifacts[usize::from(id)].holder {
            Holder::Place(p) => Some(p),
            Holder::Person(who) => town(names.people.get(who).home),
            Holder::Lost | Holder::Colony => None,
        }
        .map(|t| mark_place(names, t, Spot::Here))
        .into_iter()
        .collect(),
        Page::Of(Subject::Beast(id)) => {
            let b = &lore.beasts[usize::from(id)];
            vec![Mark {
                at: b.lair,
                spot: Spot::Here,
            }]
        }
        Page::Of(Subject::Realm(f)) => names.factions[usize::from(f)]
            .towns
            .first()
            .map(|&t| mark_place(names, t, Spot::Here))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    };
    let mut marks = here;
    for cell in rows.iter().flatten() {
        if let Some(Act::Go(Page::Of(Subject::Place(p)))) = cell.act
            && known.place(p)
        {
            let mark = mark_place(names, p, Spot::Named);
            if !marks.iter().any(|m| m.at == mark.at) {
                marks.push(mark);
            }
        }
    }
    marks
}

/// The marks and lines of battle for the battle and war `records` on a
/// page. A battle is recorded between the town its people marched from and
/// the town they marched on, so the line runs from one to the other. A war
/// declared has no field in the record, so its line joins the two realms'
/// seats. Places the colony does not know are left out, and a line is drawn
/// only when both its ends are known.
pub fn lines_of_battle(records: &[&Entry], names: &Names, known: &Known) -> (Vec<Mark>, Vec<Line>) {
    let mut marks: Vec<Mark> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut mark = |p: SettlementId, spot: Spot| -> Option<(u32, u32)> {
        if !known.place(p) {
            return None;
        }
        let m = mark_place(names, p, spot);
        if !marks.contains(&m) {
            marks.push(m);
        }
        Some(m.at)
    };
    for entry in records {
        let (from, to) = match entry.what {
            Happened::Battle {
                attacker, defender, ..
            } => (mark(attacker, Spot::Origin), mark(defender, Spot::Field)),
            Happened::WarDeclared { realm, against } | Happened::WarFor { realm, against, .. } => {
                let seat =
                    |f: sim::FactionId| names.factions[usize::from(f)].towns.first().copied();
                (
                    seat(realm).and_then(|t| mark(t, Spot::Origin)),
                    seat(against).and_then(|t| mark(t, Spot::Origin)),
                )
            }
            _ => continue,
        };
        if let (Some(from), Some(to)) = (from, to) {
            let line = Line { from, to };
            if from != to && !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    (marks, lines)
}

/// The cells of a straight line between two cells, both included.
fn line_cells(from: (u32, u32), to: (u32, u32)) -> Vec<(i64, i64)> {
    let (mut x, mut y) = (i64::from(from.0), i64::from(from.1));
    let (x1, y1) = (i64::from(to.0), i64::from(to.1));
    let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
    let (sx, sy) = ((x1 - x).signum(), (y1 - y).signum());
    let mut err = dx + dy;
    let mut cells = vec![(x, y)];
    while (x, y) != (x1, y1) {
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
        cells.push((x, y));
    }
    cells
}

/// The map with the known ruins in orange, the `lines` of battle and `marks` on it.
pub fn marked_map(
    names: &Names,
    colony: bool,
    mut rgba: Vec<u8>,
    marks: &[Mark],
    lines: &[Line],
) -> Vec<u8> {
    let known = Known::of(names, colony);
    let size = (rgba.len() as f64 / 4.0).sqrt() as u32;
    for ruin in &names.people.lore.ruins {
        if known.place(ruin.place) {
            let s = &names.settlements[usize::from(ruin.place)];
            put(&mut rgba, size, s.x.into(), s.y.into(), RUIN_MARK);
        }
    }
    for line in lines {
        for (x, y) in line_cells(line.from, line.to) {
            put(&mut rgba, size, x, y, BATTLE_LINE);
        }
    }
    for mark in marks.iter().filter(|m| m.spot == Spot::Named) {
        let (x, y) = (i64::from(mark.at.0), i64::from(mark.at.1));
        for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            put(&mut rgba, size, x + dx, y + dy, NAMED_MARK);
        }
    }
    for mark in marks.iter().filter(|m| m.spot == Spot::Origin) {
        let (x, y) = (i64::from(mark.at.0), i64::from(mark.at.1));
        for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
            put(&mut rgba, size, x + dx, y + dy, ORIGIN_MARK);
        }
    }
    for mark in marks.iter().filter(|m| m.spot == Spot::Field) {
        let (x, y) = (i64::from(mark.at.0), i64::from(mark.at.1));
        for d in -2..=2 {
            put(&mut rgba, size, x + d, y + d, PLACE_MARK);
            put(&mut rgba, size, x + d, y - d, PLACE_MARK);
        }
    }
    for mark in marks.iter().filter(|m| m.spot == Spot::Here) {
        let (x, y) = (i64::from(mark.at.0), i64::from(mark.at.1));
        for d in -3..=3 {
            for (dx, dy) in [(d, -3), (d, 3), (-3, d), (3, d)] {
                put(&mut rgba, size, x + dx, y + dy, PLACE_MARK);
            }
        }
    }
    rgba
}

/// The map beside a place page.
#[derive(Component)]
pub struct MapPane;

pub fn spawn_pane(commands: &mut Commands, left: Val, right: Val) -> Entity {
    commands
        .spawn((
            MapPane,
            ImageNode::default(),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(crate::BELOW_TOP),
                left,
                right,
                width: Val::Px(MAP_PANE),
                height: Val::Px(MAP_PANE),
                display: Display::None,
                ..default()
            },
        ))
        .id()
}

/// Shows `pixels` (a square map) in the pane, or hides it.
pub fn show_pane(
    images: &mut Assets<Image>,
    pane: &mut ImageNode,
    node: &mut Node,
    pixels: Option<Vec<u8>>,
) {
    let Some(rgba) = pixels else {
        node.display = Display::None;
        return;
    };
    let size = (rgba.len() as f64 / 4.0).sqrt() as u32;
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    pane.image = images.add(image);
    node.display = Display::Flex;
}

/// Keeps the colony's map pane showing what the open history page is about.
fn play_pane(
    sim: Res<crate::Sim>,
    view: Res<crate::View>,
    mut images: ResMut<Assets<Image>>,
    mut pane: Query<(&mut ImageNode, &mut Node), With<MapPane>>,
    mut shown: Local<Option<(State, usize, i32)>>,
) {
    let Ok((mut image, mut node)) = pane.single_mut() else {
        return;
    };
    let open = view.panel == Some(crate::Panel::History) && view.site_page.is_none();
    if !open {
        if shown.take().is_some() {
            show_pane(&mut images, &mut image, &mut node, None);
        }
        return;
    }
    let names = names_of_world(&sim.world);
    let now = (
        view.legends.clone(),
        sim.world.world_map().roads.len(),
        names.people.year,
    );
    if shown.as_ref() == Some(&now) {
        return;
    }
    *shown = Some(now);
    let pixels = page_map(
        &names,
        true,
        &view.legends,
        travel_pixels(sim.world.world_map()),
    );
    show_pane(&mut images, &mut image, &mut node, pixels);
}

/// The map for the page the reader is on, or none when it marks nothing.
fn page_map(names: &Names, colony: bool, state: &State, base: Vec<u8>) -> Option<Vec<u8>> {
    let rows = state.rows(names, colony);
    let known = Known::of(names, colony);
    let mut marks = regions_to_mark(state.page(), &rows, names, &known);
    let (fronts, lines) = lines_of_battle(&state.records(names, colony), names, &known);
    for front in fronts {
        marks.retain(|m| m.at != front.at || m.spot == Spot::Here);
        if !marks.iter().any(|m| m.at == front.at) {
            marks.push(front);
        }
    }
    (!marks.is_empty()).then(|| marked_map(names, colony, base, &marks, &lines))
}

/// A saved world being read from the title screen.
#[derive(Resource)]
pub struct Reading {
    pub atlas: Atlas,
    pub state: State,
    /// The title page Close goes back to.
    pub back: title::Page,
}

impl Reading {
    pub fn new(atlas: Atlas, back: title::Page) -> Reading {
        Reading {
            atlas,
            state: State::default(),
            back,
        }
    }
}

/// A clickable cell, and whether it is lit like a pressed button.
#[derive(Component)]
struct Link(Act, bool);

#[derive(Component)]
struct Shelf;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Legends), open)
        .add_systems(OnEnter(Screen::Playing), open_play_pane)
        .add_systems(
            Update,
            (
                read.after(scroll::ScrollSet)
                    .run_if(in_state(Screen::Legends)),
                play_pane.run_if(in_state(Screen::Playing)),
            ),
        );
}

fn open_play_pane(mut commands: Commands) {
    let pane = spawn_pane(
        &mut commands,
        Val::Px(8.0 + crate::PANEL_WIDTH + 28.0),
        Val::Auto,
    );
    commands.entity(pane).insert(DespawnOnExit(Screen::Playing));
}

fn open(mut commands: Commands) {
    commands.spawn((Camera2d, DespawnOnExit(Screen::Legends)));
    let list = scroll::spawn(
        &mut commands,
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            padding: UiRect::all(Val::Px(24.0)),
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(5.0),
            ..default()
        },
        Val::Percent(100.0),
        (),
    );
    commands.entity(list.viewport).insert((row_scroll(), Shelf));
    commands
        .entity(list.wrapper)
        .insert(DespawnOnExit(Screen::Legends));
    let pane = spawn_pane(&mut commands, Val::Auto, Val::Px(24.0));
    commands.entity(pane).insert(DespawnOnExit(Screen::Legends));
}

/// Clicks and Esc, then the page redrawn if it changed.
#[allow(clippy::too_many_arguments)]
fn read(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut reading: ResMut<Reading>,
    mut input: MessageReader<KeyboardInput>,
    mut links: Query<(&Hovered, &Link, &mut BackgroundColor)>,
    mut shelf: Query<(Entity, &mut Scroll), With<Shelf>>,
    mut shown: Local<Vec<Row>>,
    mut last: Local<usize>,
    mut mapped: Local<Option<State>>,
    mut images: ResMut<Assets<Image>>,
    mut pane: Query<(&mut ImageNode, &mut Node), With<MapPane>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let mut act = None;
    for (hovered, link, mut color) in &mut links {
        *color = BackgroundColor(button_color(link.1, hovered.get()));
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            act = Some(link.0);
        }
    }
    let typing = reading.state.typing();
    if typing {
        for key in input.read() {
            reading.state.type_key(key);
        }
    } else {
        input.clear();
    }
    if mouse.just_pressed(MouseButton::Left) && act.is_none() {
        reading.state.blur();
    }
    if keyboard.just_pressed(KeyCode::Escape) && !typing {
        act = Some(if reading.state.searching() {
            Act::Clear
        } else if reading.state.can_back() {
            Act::Back
        } else {
            Act::Close
        });
    }
    if act == Some(Act::Close) {
        commands.insert_resource(title::Return(reading.back.clone()));
        shown.clear();
        next.set(Screen::Title);
        return;
    }
    let reading = &mut *reading;
    let names = names_of_atlas(&reading.atlas);
    if let Some(act) = act {
        reading.state.apply(act, &names, false);
    }
    let Ok((shelf, mut bar)) = shelf.single_mut() else {
        return;
    };
    sync(&mut bar, &mut reading.state, &names, false, &mut last);
    if mapped.as_ref() != Some(&reading.state)
        && let Ok((mut image, mut node)) = pane.single_mut()
    {
        let base = crate::newworld::preview_settled(&reading.atlas);
        let pixels = page_map(&names, false, &reading.state, base);
        *mapped = Some(reading.state.clone());
        show_pane(&mut images, &mut image, &mut node, pixels);
    }
    let rows = reading.state.rows(&names, false);
    if *shown != rows {
        draw(&mut commands, shelf, &rows);
        *shown = rows;
    }
}

fn draw(commands: &mut Commands, shelf: Entity, rows: &[Row]) {
    commands.entity(shelf).despawn_related::<Children>();
    for row in rows {
        let cells: Vec<Entity> = row
            .iter()
            .enumerate()
            .map(|(i, cell)| draw_cell(commands, cell, i == 0))
            .collect();
        let line = commands
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                ..default()
            })
            .add_children(&cells)
            .id();
        commands.entity(shelf).add_child(line);
    }
}

fn draw_cell(commands: &mut Commands, cell: &Cell, first: bool) -> Entity {
    let size = if cell.look == Look::Heading {
        22.0
    } else {
        16.0
    };
    let text = (
        Text::new(cell.spaced(first)),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(tint(cell.look).unwrap_or(Color::WHITE)),
    );
    match cell.act {
        Some(act) => commands
            .spawn((
                Hovered::default(),
                Node {
                    padding: UiRect::axes(Val::Px(3.0), Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                Link(act, cell.look == Look::Field(true)),
            ))
            .with_child(text)
            .id(),
        None => commands.spawn(text).id(),
    }
}

/// A row as the reader sees it, which the search looks through.
pub fn text(row: &Row) -> String {
    let mut out = String::new();
    for cell in row {
        if !out.is_empty() && !cell.text.starts_with([',', '.', ';', ':']) {
            out.push(' ');
        }
        out.push_str(&cell.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atlas() -> Atlas {
        Atlas::generate(5, 65)
    }

    fn linked(rows: &[Row], pick: impl Fn(Subject) -> bool) -> Option<Act> {
        rows.iter().flatten().find_map(|c| match c.act {
            Some(Act::Go(Page::Of(s))) if pick(s) => c.act,
            _ => None,
        })
    }

    #[test]
    fn the_first_page_reads_as_plain_sentences() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let rows = State::default().rows(&names, false);
        assert!(rows.len() > 5);
        let lines: Vec<String> = rows.iter().map(text).collect();
        assert!(lines.iter().all(|l| l.is_ascii()), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Year 0: ")), "{lines:?}");
    }

    #[test]
    fn a_beasts_legends_page_describes_what_it_is_made_of_and_how_it_is_built() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        state.apply(Act::Go(Page::Of(Subject::Beast(0))), &names, false);
        let rows = state.rows(&names, false);
        let lines: Vec<String> = rows.iter().map(text).collect();
        let brief = crate::beastlore::brief_of_lore(&names, 0).unwrap();
        let told = crate::beastlore::describe(names.history_seed, &brief, None);
        for para in &told {
            assert!(lines.contains(para), "{para} in {lines:?}");
        }
        assert!(lines.iter().all(|l| l.is_ascii()), "{lines:?}");
    }

    #[test]
    fn clicking_a_name_opens_that_person_with_their_own_records() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        let go = linked(&state.rows(&names, false), |s| {
            matches!(s, Subject::Person(_))
        })
        .expect("a person is named on the first page");
        state.apply(go, &names, false);
        let Page::Of(Subject::Person(id)) = state.page() else {
            panic!("opened {:?}", state.page());
        };
        let rows = state.rows(&names, false);
        assert_eq!(rows[2][0].text, names.people.get(id).name());
        let own = life_of(&names, id).len();
        assert!(own > 1, "the person was named by a record of theirs");
        let shown = rows.iter().filter(|r| text(r).starts_with("Year ")).count();
        assert_eq!(shown, own.min(PAGE));
    }

    #[test]
    fn a_person_page_links_to_their_mother_and_children() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let (id, mother) = (0..names.people.len() as u32)
            .find_map(|i| names.people.get(i).mother.map(|m| (i, m)))
            .expect("someone has a mother on record");
        let mut state = State::default();
        state.apply(Act::Go(Page::Of(Subject::Person(id))), &names, false);
        let rows = state.rows(&names, false);
        let up = linked(&rows, |s| s == Subject::Person(mother));
        assert!(up.is_some(), "the mother is a link");
        state.apply(up.unwrap(), &names, false);
        assert_eq!(state.page(), Page::Of(Subject::Person(mother)));
        let rows = state.rows(&names, false);
        assert!(linked(&rows, |s| s == Subject::Person(id)).is_some());
    }

    #[test]
    fn an_elf_of_no_father_is_born_of_nature_and_one_with_a_father_is_not() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let page = |id: u32| {
            let mut state = State::default();
            state.apply(Act::Go(Page::Of(Subject::Person(id))), &names, false);
            state
                .rows(&names, false)
                .iter()
                .map(text)
                .collect::<Vec<_>>()
        };
        let fatherless = (0..names.people.len() as u32)
            .find(|&i| names.people.born_of(i).is_some())
            .expect("an elf of no father in the test world");
        let rows = page(fatherless);
        let sire = names.people.born_of(fatherless).unwrap();
        assert!(rows.contains(&format!("Born of {sire}.")), "{rows:?}");
        assert!(!rows.iter().any(|r| r.starts_with("Father:")));
        let fathered = (0..names.people.len() as u32)
            .find(|&i| names.people.get(i).father.is_some())
            .unwrap();
        assert!(!page(fathered).iter().any(|r| r.starts_with("Born of")));
    }

    #[test]
    fn a_clicked_name_says_what_it_means_unless_it_is_goblin() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let says = |page: Page| {
            let mut state = State::default();
            state.apply(Act::Go(page), &names, false);
            state
                .rows(&names, false)
                .iter()
                .any(|r| text(r).contains("means "))
        };
        let (mut rooted, mut goblin) = (0, 0);
        for id in 0..names.people.len() as u32 {
            let p = names.people.get(id);
            if p.folk == sim::Folk::Goblin && !p.demon {
                assert!(!says(Page::Of(Subject::Person(id))));
                goblin += 1;
            } else if id % 7 == 0 {
                assert!(says(Page::Of(Subject::Person(id))), "{}", p.name());
                rooted += 1;
            }
        }
        assert!(rooted > 0 && goblin > 0, "{rooted} {goblin}");
        for (f, faction) in names.factions.iter().enumerate() {
            let page = Page::Of(Subject::Realm(f as sim::FactionId));
            assert_eq!(says(page), faction.folk != sim::Folk::Goblin);
        }
        let town = names
            .settlements
            .iter()
            .position(|s| names.factions[usize::from(s.faction)].folk != sim::Folk::Goblin);
        assert!(says(Page::Of(
            Subject::Place(town.unwrap() as SettlementId)
        )));
    }

    fn page_text(names: &Names, who: Subject) -> Vec<String> {
        let mut state = State::default();
        state.apply(Act::Go(Page::Of(who)), names, false);
        state.rows(names, false).iter().map(text).collect()
    }

    #[test]
    fn a_person_page_counts_the_records_that_tell_of_them() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let who = Subject::Person(0);
        let n = life_of(&names, 0).len();
        let rows = page_text(&names, who);
        let want = format!("{n} entries tell of this life.");
        assert!(rows.contains(&want), "{n} {rows:?}");
        let p = names.people.get(0);
        assert!(
            rows[3].contains(&p.folk.name().to_lowercase()),
            "folk is named: {}",
            rows[3]
        );
    }

    #[test]
    fn an_artifact_page_says_what_it_is_who_made_it_holds_it_and_its_traits() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let all = &names.people.lore.artifacts;
        assert!(!all.is_empty(), "the test world has great works");
        for (i, a) in all.iter().enumerate() {
            let rows = page_text(&names, Subject::Artifact(i as u16));
            assert_eq!(rows[2], a.name);
            assert!(rows[3].starts_with("A great "), "{}", rows[3]);
            assert!(rows[3].contains(&names.people.get(a.maker).name()));
            assert!(rows.iter().any(|r| r.starts_with("Traits: ")), "{rows:?}");
            assert!(rows.iter().any(|r| r.contains("tell")), "{rows:?}");
        }
    }

    #[test]
    fn traits_are_those_of_the_item_the_artifact_becomes() {
        let have = |rows: &[Row]| text(&rows[0]);
        for id in 0..40u16 {
            let rows = trait_rows(id, sim::Work::Sword);
            let now = sim::lore_magic(id, sim::Work::Sword, sim::LEGEND_START);
            let first = now.traits[0].expect("a legend of tier 2 wakes a first trait");
            assert_eq!(have(&rows), format!("Traits: {}.", first.def().name));
            let grown = sim::lore_magic(id, sim::Work::Sword, sim::MAX_POWER);
            assert_eq!(rows.len() == 2, grown.traits[1].is_some());
        }
    }

    #[test]
    fn realms_and_places_filter_the_records_to_their_own() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        state.apply(Act::Top(Page::Realms), &names, false);
        let rows = state.rows(&names, false);
        assert_eq!(rows.len(), 3 + atlas.factions.len());
        let go = linked(&rows, |s| s == Subject::Realm(1)).expect("realm 1 listed");
        state.apply(go, &names, false);
        let all = names.people.history.len();
        let own = names
            .people
            .history
            .about(Subject::Realm(1), |p| names.faction_of(p))
            .len();
        assert!(own > 0 && own < all, "{own} of {all}");
        state.apply(Act::Top(Page::Places), &names, false);
        let go =
            linked(&state.rows(&names, false), |s| s == Subject::Place(0)).expect("place 0 listed");
        state.apply(go, &names, false);
        let rows = state.rows(&names, false);
        assert!(rows.iter().any(|r| text(r).contains("settled")));
    }

    #[test]
    fn back_returns_and_the_list_scrolls_within_its_ends() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        let first = state.rows(&names, false);
        state.apply(Act::Earlier, &names, false);
        assert_eq!(
            state.rows(&names, false),
            first,
            "no earlier than the start"
        );
        state.apply(Act::Later, &names, false);
        assert_ne!(state.rows(&names, false), first);
        state.apply(Act::Latest, &names, false);
        let last = state.rows(&names, false);
        state.apply(Act::Later, &names, false);
        state.scroll_to(usize::MAX, &names, false);
        assert_eq!(state.rows(&names, false), last, "no later than the end");
        let up = state.scroll() - 1;
        state.scroll_to(up, &names, false);
        assert_ne!(state.rows(&names, false), last);
        state.apply(Act::Go(Page::Realms), &names, false);
        assert!(state.can_back());
        state.apply(Act::Back, &names, false);
        assert_eq!(state.page(), Page::Years);
        state.apply(Act::Back, &names, false);
        assert_eq!(state.page(), Page::Years, "back from the first page stays");
    }

    #[test]
    fn the_map_marks_the_subject_of_the_page_and_the_places_its_rows_name() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let known = Known::of(&names, false);
        let at = |p: SettlementId| {
            let s = &names.settlements[usize::from(p)];
            (s.x, s.y)
        };
        let marks = |page| {
            let mut state = State::default();
            state.apply(Act::Go(page), &names, false);
            regions_to_mark(page, &state.rows(&names, false), &names, &known)
        };
        let here = |marks: &[Mark]| -> Vec<(u32, u32)> {
            marks
                .iter()
                .filter(|m| m.spot == Spot::Here)
                .map(|m| m.at)
                .collect()
        };

        let years = marks(Page::Years);
        assert!(!years.is_empty(), "the first rows name towns");
        assert!(years.iter().all(|m| m.spot == Spot::Named));

        let town = (0..names.settlements.len() as SettlementId)
            .find(|&p| names.people.living_at(Home::Town(p)) > 0)
            .unwrap();
        assert_eq!(here(&marks(Page::Of(Subject::Place(town)))), [at(town)]);

        let lives = (0..names.people.len() as sim::PersonId)
            .find_map(|id| match names.people.get(id).home {
                Home::Town(t) => Some((id, t)),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            here(&marks(Page::Of(Subject::Person(lives.0)))),
            [at(lives.1)]
        );

        let lore = &names.people.lore;
        if !lore.beasts.is_empty() {
            assert_eq!(
                here(&marks(Page::Of(Subject::Beast(0)))),
                [lore.beasts[0].lair]
            );
        }
        let kept = lore
            .artifacts
            .iter()
            .position(|a| matches!(a.holder, Holder::Place(_)));
        if let Some(i) = kept {
            let Holder::Place(p) = lore.artifacts[i].holder else {
                unreachable!()
            };
            assert_eq!(here(&marks(Page::Of(Subject::Artifact(i as u16)))), [at(p)]);
        }
    }

    #[test]
    fn a_region_named_and_subject_is_marked_once_as_the_subject() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let known = Known::of(&names, false);
        let page = Page::Of(Subject::Place(0));
        let rows = vec![vec![place_link(&names, 0)]];
        let marks = regions_to_mark(page, &rows, &names, &known);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].spot, Spot::Here);
    }

    #[test]
    fn the_map_leaves_out_places_the_colony_does_not_know() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let known = Known::of(&names, true);
        let unknown = (0..names.settlements.len() as SettlementId)
            .find(|&p| !known.place(p))
            .expect("the colony knows few towns");
        let rows = vec![vec![place_link(&names, unknown)]];
        assert!(regions_to_mark(Page::Years, &rows, &names, &known).is_empty());
    }

    #[test]
    fn marking_the_map_paints_the_box_and_the_crosses() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let size = 65u32;
        let base = vec![0u8; (size * size * 4) as usize];
        let marks = [
            Mark {
                at: (20, 20),
                spot: Spot::Here,
            },
            Mark {
                at: (40, 40),
                spot: Spot::Named,
            },
        ];
        let out = marked_map(&names, false, base, &marks, &[]);
        let px = |x: usize, y: usize| out[(y * size as usize + x) * 4..][..3].to_vec();
        assert_eq!(px(17, 20), PLACE_MARK);
        assert_eq!(px(40, 40), NAMED_MARK);
        assert_eq!(px(41, 40), NAMED_MARK);
    }

    fn records_where<'a>(names: &'a Names, f: impl Fn(&Happened) -> bool) -> Vec<&'a Entry> {
        names
            .people
            .history
            .entries()
            .iter()
            .filter(|e| f(&e.what))
            .collect()
    }

    fn cell(names: &Names, p: SettlementId) -> (u32, u32) {
        let s = &names.settlements[usize::from(p)];
        (s.x, s.y)
    }

    #[test]
    fn a_battle_draws_a_line_from_where_it_set_out_to_the_field() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let known = Known::of(&names, false);
        let battles = records_where(&names, |h| matches!(h, Happened::Battle { .. }));
        let entry = battles
            .iter()
            .find(|e| {
                matches!(e.what, Happened::Battle { attacker, defender, .. }
                    if cell(&names, attacker) != cell(&names, defender))
            })
            .expect("a world has battles");
        let Happened::Battle {
            attacker, defender, ..
        } = entry.what
        else {
            unreachable!()
        };
        let (marks, lines) = lines_of_battle(&[entry], &names, &known);
        let (from, to) = (cell(&names, attacker), cell(&names, defender));
        assert_eq!(lines, [Line { from, to }]);
        assert!(marks.contains(&Mark {
            at: from,
            spot: Spot::Origin
        }));
        assert!(marks.contains(&Mark {
            at: to,
            spot: Spot::Field
        }));
    }

    #[test]
    fn a_declared_war_joins_the_seats_of_both_realms() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let known = Known::of(&names, false);
        let seat = |f: sim::FactionId| names.factions[usize::from(f)].towns.first().copied();
        let wars = records_where(&names, |h| {
            matches!(h, Happened::WarDeclared { realm, against }
                | Happened::WarFor { realm, against, .. }
                if seat(*realm).is_some() && seat(*against).is_some())
        });
        let entry = wars.first().expect("a world has wars");
        let (Happened::WarDeclared { realm, against } | Happened::WarFor { realm, against, .. }) =
            entry.what
        else {
            unreachable!()
        };
        let (_, lines) = lines_of_battle(&[entry], &names, &known);
        let ends = (
            cell(&names, seat(realm).unwrap()),
            cell(&names, seat(against).unwrap()),
        );
        assert!(
            lines.is_empty()
                || lines
                    == [Line {
                        from: ends.0,
                        to: ends.1
                    }]
        );
        assert_eq!(lines.is_empty(), ends.0 == ends.1);
    }

    #[test]
    fn battles_at_places_the_colony_does_not_know_are_left_out() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let known = Known::of(&names, true);
        let battles = records_where(&names, |h| matches!(h, Happened::Battle { .. }));
        for entry in battles {
            let Happened::Battle {
                attacker, defender, ..
            } = entry.what
            else {
                unreachable!()
            };
            let (marks, lines) = lines_of_battle(&[entry], &names, &known);
            for m in &marks {
                assert!(
                    [attacker, defender]
                        .iter()
                        .any(|&p| known.place(p) && cell(&names, p) == m.at)
                );
            }
            let both = known.place(attacker) && known.place(defender);
            assert_eq!(
                lines.is_empty(),
                !both || cell(&names, attacker) == cell(&names, defender)
            );
        }
        let unknown = records_where(&names, |h| {
            matches!(h, Happened::Battle { attacker, defender, .. }
                if !known.place(*attacker) && !known.place(*defender))
        });
        for entry in unknown {
            assert_eq!(lines_of_battle(&[entry], &names, &known), (vec![], vec![]));
        }
    }

    #[test]
    fn pages_with_no_battle_or_war_draw_no_lines() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let known = Known::of(&names, false);
        let rest = records_where(&names, |h| {
            !matches!(
                h,
                Happened::Battle { .. } | Happened::WarDeclared { .. } | Happened::WarFor { .. }
            )
        });
        assert!(!rest.is_empty());
        assert_eq!(lines_of_battle(&rest, &names, &known), (vec![], vec![]));
        let mut state = State::default();
        state.apply(Act::Top(Page::Realms), &names, false);
        assert!(state.records(&names, false).is_empty());
    }

    #[test]
    fn the_line_of_battle_is_painted_between_its_ends() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let size = 65u32;
        let base = vec![0u8; (size * size * 4) as usize];
        let line = Line {
            from: (10, 10),
            to: (30, 20),
        };
        let out = marked_map(&names, false, base, &[], &[line]);
        let px = |x: usize, y: usize| out[(y * size as usize + x) * 4..][..3].to_vec();
        assert_eq!(px(10, 10), BATTLE_LINE);
        assert_eq!(px(30, 20), BATTLE_LINE);
        assert_eq!(px(20, 15), BATTLE_LINE);
        assert_eq!(px(10, 20), [0, 0, 0]);
        assert_eq!(line_cells((3, 3), (3, 3)), [(3, 3)]);
    }

    #[test]
    fn the_colony_is_a_place_once_there_is_one() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        state.apply(Act::Top(Page::Places), &names, false);
        let cold = state.rows(&names, false);
        let live = state.rows(&names, true);
        // Played, only the places the colony knows are listed, and the colony.
        let places = |rows: &[Row]| {
            rows.iter()
                .filter(|r| r.iter().any(|c| c.text == ", of the"))
                .count()
        };
        assert_eq!(places(&cold), atlas.settlements.len().min(PAGE));
        assert!(places(&live) < places(&cold));
        assert!(linked(&live, |s| s == Subject::Colony).is_some());
        assert!(linked(&cold, |s| s == Subject::Colony).is_none());
    }

    #[test]
    fn words_after_a_name_keep_their_spacing() {
        let cell = |t: &str| Cell {
            text: t.into(),
            act: None,
            look: Look::Plain,
        };
        assert_eq!(cell("of").spaced(false), " of");
        assert_eq!(cell(", ruled by").spaced(false), ", ruled by");
        assert_eq!(cell("Year 3:").spaced(true), "Year 3:");
    }

    #[test]
    fn the_history_screen_has_a_bar_over_rows_and_it_moves_the_reader() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = bevy::ecs::world::World::new();
        world.run_system_once(open).unwrap();
        let mut shelves = world.query_filtered::<Entity, With<Shelf>>();
        let shelf = shelves.single(&world).unwrap();
        crate::scroll::assert_has_bar(&mut world, shelf);
        assert!(
            !world.get::<Scroll>(shelf).unwrap().measured,
            "counted in rows"
        );
    }

    #[test]
    fn dragging_the_bar_moves_the_reader_and_the_buttons_move_the_bar() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        let mut scroll = row_scroll();
        let mut last = 0;
        sync(&mut scroll, &mut state, &names, false, &mut last);
        let (total, visible) = state.extent(&names, false);
        assert!(total > visible, "the world has a long history");
        assert!(!scroll.bar.fits());
        let track = 200.0;
        scroll.bar.press(track, 5.0);
        scroll.bar.drag(track, 5.0 + track / 2.0);
        sync(&mut scroll, &mut state, &names, false, &mut last);
        assert!(state.scroll() > 0, "the thumb moved the list");
        assert_eq!(state.scroll(), scroll.bar.row());
        scroll.bar.release();
        state.apply(Act::Latest, &names, false);
        sync(&mut scroll, &mut state, &names, false, &mut last);
        assert_eq!(scroll.bar.row(), total - visible, "Latest moved the thumb");
        scroll.bar.press(track, 0.0);
        sync(&mut scroll, &mut state, &names, false, &mut last);
        assert_eq!(
            state.scroll(),
            total - visible - visible,
            "a track click pages up"
        );
        state.apply(Act::Top(Page::Realms), &names, false);
        sync(&mut scroll, &mut state, &names, false, &mut last);
        assert_eq!(scroll.bar.row(), 0, "a new page starts at the top");
    }

    #[test]
    fn a_life_page_lists_birth_battles_works_children_and_death_in_order() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let fighter = (0..names.people.len() as u32)
            .find(|&i| {
                names
                    .people
                    .history
                    .traces_of(i)
                    .any(|t| matches!(t.what, Deed::Fought { fell: true, .. }))
            })
            .expect("someone fell in a battle");
        let rows = page_text(&names, Subject::Person(fighter));
        let years: Vec<&String> = rows.iter().filter(|r| r.starts_with("Year ")).collect();
        let p = names.people.get(fighter);
        assert!(years[0].contains("was born"), "{years:?}");
        assert!(
            years
                .iter()
                .any(|r| r.contains("in the attack from") || r.contains("in the defence of")),
            "{years:?}"
        );
        let last = years.last().unwrap();
        assert!(last.contains("at the age of"), "{last}");
        let nums: Vec<i32> = years
            .iter()
            .map(|r| r[5..].split(':').next().unwrap().parse().unwrap())
            .collect();
        assert!(
            nums.windows(2).all(|w| w[0] <= w[1]),
            "{nums:?} {}",
            p.name()
        );
    }

    #[test]
    fn each_ring_has_a_page_linked_from_its_holder() {
        // The first small world with an elven ruler's child to have a ring.
        let atlas = (1..40)
            .map(|seed| Atlas::generate(seed, 65))
            .find(|a| a.people.rings.iter().any(|r| r.holder().is_some()))
            .expect("some world with a held ring");
        let names = names_of_atlas(&atlas);
        let (id, holder) = (0..)
            .zip(&names.people.rings)
            .find_map(|(i, r)| Some((i, r.holder()?)))
            .unwrap();
        let person = page_text(&names, Subject::Person(holder));
        let name = lesser_ring_name(&names, &names.people.rings[id as usize]);
        assert!(person.iter().any(|r| r.ends_with(&name)), "{person:?}");
        let page = page_text(&names, Subject::LesserRing(id));
        assert!(
            page.iter().any(|r| r.starts_with("Made in year ")),
            "{page:?}"
        );
        assert!(
            page.iter()
                .any(|r| r.starts_with("Year ")
                    && r.contains(names.people.get(holder).given.as_str())),
            "{page:?}"
        );
        assert!(page.iter().all(|r| r.is_ascii()), "{page:?}");
    }
}
