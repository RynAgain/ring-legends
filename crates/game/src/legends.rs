//! The history viewer: every record of the world's history as a plain
//! sentence, by year, with names that open a person, a town or a realm and
//! its own records (see 02, "How history reaches the player"). It is shown
//! from the title screen for a saved world and in play as a panel.
//!
//! The model (what rows a page has and what a click does) is plain data,
//! so it is tested without a window; the Bevy part only draws the rows.

use crate::scroll::{self, Bar, Scroll, reconcile};
use crate::{Screen, button_color, title};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use sim::{Atlas, Entry, Home, Names, Seg, SettlementId, SettlementKind, Subject, World};
use std::path::PathBuf;

/// Records shown at once.
const PAGE: usize = 14;
/// Rows the wheel moves for each notch.
const WHEEL_ROWS: f32 = 3.0;
/// Screen height of a row, to turn trackpad pixels into rows.
const ROW_PX: f32 = 20.0;
/// Names listed for a person's children before "and more".
const MOST_CHILDREN: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    /// Every record, oldest first.
    Years,
    Realms,
    Places,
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
}

impl Default for State {
    fn default() -> State {
        State {
            frames: vec![Frame {
                page: Page::Years,
                scroll: 0,
            }],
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
        match act {
            Act::Go(page) if page != self.page() => self.frames.push(top(page)),
            Act::Top(page) => self.frames = vec![top(page)],
            Act::Back if self.frames.len() > 1 => {
                self.frames.pop();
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
        (body(self.page(), names, colony).len(), PAGE)
    }

    pub fn scroll_to(&mut self, row: usize, names: &Names, colony: bool) {
        let most = body(self.page(), names, colony).len().saturating_sub(PAGE);
        self.frames
            .last_mut()
            .expect("a page is always open")
            .scroll = row.min(most);
    }

    /// Every row on screen: the buttons, the page's head, a screenful of
    /// its list and how far down that is.
    pub fn rows(&self, names: &Names, colony: bool) -> Vec<Row> {
        let page = self.page();
        let mut rows = vec![controls(self.frames.len() > 1)];
        rows.extend(head(page, names));
        let list = body(page, names, colony);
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
    entry
        .sentence(names)
        .into_iter()
        .map(|Seg { text, link: to }| match to {
            Some(to) => link(text, to),
            None => plain(text),
        })
        .collect()
}

/// The facts at the top of a page, before its list.
fn head(page: Page, names: &Names) -> Vec<Row> {
    match page {
        Page::Years => {
            let n = names.people.history.len();
            vec![
                heading(format!(
                    "History of the world: {n} records up to year {}",
                    names.people.year
                )),
                vec![plain(format!(
                    "Made from {} years of history, history seed {}",
                    names.length, names.history_seed
                ))],
            ]
        }
        Page::Realms => vec![heading("Realms")],
        Page::Places => vec![heading("Places")],
        Page::Of(Subject::Realm(f)) => realm_head(names, f),
        Page::Of(Subject::Place(p)) => place_head(names, p),
        Page::Of(Subject::Person(p)) => person_head(names, p),
        Page::Of(Subject::Colony) => vec![heading("The colony")],
    }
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
    let mut towns = vec![plain("Places:")];
    towns.extend(faction.towns.iter().map(|&t| place_link(names, t)));
    rows.push(towns);
    rows
}

fn place_head(names: &Names, p: SettlementId) -> Vec<Row> {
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
    rows
}

fn person_head(names: &Names, id: sim::PersonId) -> Vec<Row> {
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
    for (f, faction) in names.factions.iter().enumerate() {
        if faction.ruler == Some(id) {
            rows.push(vec![
                plain("Rules the"),
                realm_link(names, f as sim::FactionId),
            ]);
        }
    }
    rows
}

/// The list under a page's head: records, or the realms and places. Only
/// the rows on screen are written out, since a world has hundreds of records.
enum List<'a> {
    Records(Vec<&'a Entry>),
    Rows(Vec<Row>),
}

impl List<'_> {
    fn len(&self) -> usize {
        match self {
            List::Records(r) => r.len(),
            List::Rows(r) => r.len(),
        }
    }

    fn window(&self, names: &Names, from: usize, to: usize) -> Vec<Row> {
        match self {
            List::Records(r) => r[from..to].iter().map(|e| sentence_row(names, e)).collect(),
            List::Rows(r) => r[from..to].to_vec(),
        }
    }
}

fn body<'a>(page: Page, names: &'a Names, colony: bool) -> List<'a> {
    let history = &names.people.history;
    match page {
        Page::Years => List::Records(history.entries().iter().collect()),
        Page::Of(who) => List::Records(history.about(who, |p| names.faction_of(p))),
        Page::Realms => List::Rows(
            names
                .factions
                .iter()
                .enumerate()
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
        Page::Places => {
            let mut rows: Vec<Row> = colony
                .then(|| vec![link("The colony", Subject::Colony)])
                .into_iter()
                .collect();
            rows.extend((0..names.settlements.len() as SettlementId).map(|p| {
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

/// A saved world being read from the title screen.
#[derive(Resource)]
pub struct Reading {
    pub dir: PathBuf,
    pub atlas: Atlas,
    pub state: State,
}

impl Reading {
    pub fn new(dir: PathBuf, atlas: Atlas) -> Reading {
        Reading {
            dir,
            atlas,
            state: State::default(),
        }
    }
}

#[derive(Component)]
struct Link(Act);

#[derive(Component)]
struct Shelf;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Legends), open).add_systems(
        Update,
        read.after(scroll::ScrollSet)
            .run_if(in_state(Screen::Legends)),
    );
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
}

/// Clicks and Esc, then the page redrawn if it changed.
#[allow(clippy::too_many_arguments)]
fn read(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut reading: ResMut<Reading>,
    mut links: Query<(&Hovered, &Link, &mut BackgroundColor)>,
    mut shelf: Query<(Entity, &mut Scroll), With<Shelf>>,
    mut shown: Local<Vec<Row>>,
    mut last: Local<usize>,
    mut next: ResMut<NextState<Screen>>,
) {
    let mut act = None;
    for (hovered, link, mut color) in &mut links {
        *color = BackgroundColor(button_color(false, hovered.get()));
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            act = Some(link.0);
        }
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        act = Some(if reading.state.can_back() {
            Act::Back
        } else {
            Act::Close
        });
    }
    if act == Some(Act::Close) {
        commands.insert_resource(title::Return(title::Page::World(reading.dir.clone())));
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
                Link(act),
            ))
            .with_child(text)
            .id(),
        None => commands.spawn(text).id(),
    }
}

/// What the readers of this page see as its list, for tests and drawing.
#[cfg(test)]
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
        assert_eq!(rows[1][0].text, names.people.get(id).name());
        let who = Subject::Person(id);
        let own = names
            .people
            .history
            .about(who, |p| names.faction_of(p))
            .len();
        assert!(own > 0, "the person was named by a record of theirs");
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

    #[test]
    fn realms_and_places_filter_the_records_to_their_own() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        state.apply(Act::Top(Page::Realms), &names, false);
        let rows = state.rows(&names, false);
        assert_eq!(rows.len(), 2 + atlas.factions.len());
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
    fn the_colony_is_a_place_only_in_play() {
        let atlas = atlas();
        let names = names_of_atlas(&atlas);
        let mut state = State::default();
        state.apply(Act::Top(Page::Places), &names, false);
        let cold = state.rows(&names, false);
        let live = state.rows(&names, true);
        assert_eq!(live.len(), cold.len() + 1);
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
}
