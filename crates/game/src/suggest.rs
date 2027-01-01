//! Offers to save a stamp when the player keeps placing the same piece by
//! hand. Kept by the client; only the kinds the player dismissed are
//! written, to `stamp-hints.txt` beside `feel.txt`, so saves do not change.

use std::collections::BTreeSet;
use std::path::Path;

use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use crate::*;

const FILE: &str = "stamp-hints.txt";
/// Widest the box of repeats may be, in tiles.
pub const BOX: i32 = 10;
/// Beds and bedrooms are repeated more than other pieces before it asks.
const BEDS: usize = 6;
const OTHERS: usize = 4;
/// Placements remembered; the oldest fall off.
const MEMORY: usize = 200;

/// One hand placement: which kind of piece, and the tiles it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Placed {
    key: String,
    name: String,
    area: Area,
}

/// What the suggestion row says: a kind, how many, and the box to capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub key: String,
    pub name: String,
    pub count: usize,
    pub area: Area,
}

#[derive(Default)]
pub struct Suggest {
    /// The world these placements were made in (see `Sim::era`).
    era: u64,
    placed: Vec<Placed>,
    dismissed: BTreeSet<String>,
    pub offer: Option<Offer>,
}

/// The kind a command places, if it is a piece or zone worth repeating.
fn kind_of(command: &Command) -> Option<(String, String)> {
    match *command {
        Command::PlanFurniture { furniture, .. }
        | Command::PlanPiece {
            piece: Piece::Furniture(furniture),
            ..
        } => match furniture {
            Furniture::Annex => None,
            Furniture::Belt(_) => Some(("belt".into(), "Belt".into())),
            f => {
                let name = match f {
                    Furniture::Workshop(kind) => format!("{kind:?}"),
                    other => format!("{other:?}"),
                };
                Some((name.to_lowercase(), name))
            }
        },
        Command::SetZone {
            zone: Some(zone), ..
        } => Some((
            format!("zone-{}", format!("{zone:?}").to_lowercase()),
            zone_name(zone),
        )),
        _ => None,
    }
}

fn zone_name(zone: ZoneKind) -> String {
    format!("{zone:?}")
}

fn threshold(key: &str) -> usize {
    if key == "bed" || key == "zone-bedroom" {
        BEDS
    } else {
        OTHERS
    }
}

fn union(a: Area, b: Area) -> Area {
    let (lo, hi) = (a.min(), a.max());
    let (lo2, hi2) = (b.min(), b.max());
    Area::new(
        Pos::new(lo.x.min(lo2.x), lo.y.min(lo2.y), lo.z.min(lo2.z)),
        Pos::new(hi.x.max(hi2.x), hi.y.max(hi2.y), hi.z.max(hi2.z)),
    )
}

impl Suggest {
    /// Notes a command the player gave by hand. `more` is a later tile of
    /// a brush stroke already counted.
    pub fn note(&mut self, era: u64, command: &Command, more: bool) {
        if self.era != era {
            *self = Suggest {
                era,
                dismissed: std::mem::take(&mut self.dismissed),
                ..Suggest::default()
            };
        }
        let Some((key, name)) = kind_of(command) else {
            return;
        };
        let (area, tiles) = match *command {
            Command::PlanFurniture { area, .. } | Command::PlanPiece { area, .. } => (area, true),
            Command::SetZone { area, .. } => (area, false),
            _ => return,
        };
        if self.dismissed.contains(&key) || area.min().z != area.max().z {
            return;
        }
        if !tiles && more {
            return;
        }
        let pieces: Vec<Area> = if tiles {
            area.positions().map(Area::single).collect()
        } else {
            vec![area]
        };
        for piece in pieces {
            if self.placed.iter().any(|p| p.key == key && p.area == piece) {
                continue;
            }
            self.placed.push(Placed {
                key: key.clone(),
                name: name.clone(),
                area: piece,
            });
            if self.placed.len() > MEMORY {
                self.placed.remove(0);
            }
            if self.offer.is_none() {
                self.offer = self.find(&key, piece);
            }
        }
    }

    /// A box of `BOX` tiles around `fresh` holding enough of `key`.
    fn find(&self, key: &str, fresh: Area) -> Option<Offer> {
        let need = threshold(key);
        let (lo, hi) = (fresh.min(), fresh.max());
        for x0 in (hi.x - BOX + 1)..=lo.x {
            for y0 in (hi.y - BOX + 1)..=lo.y {
                let window = Area::new(
                    Pos::new(x0, y0, lo.z),
                    Pos::new(x0 + BOX - 1, y0 + BOX - 1, lo.z),
                );
                let inside: Vec<&Placed> = self
                    .placed
                    .iter()
                    .filter(|p| p.key == key && inside(window, p.area))
                    .collect();
                let count: usize = inside.len();
                if count >= need {
                    let area = inside
                        .iter()
                        .skip(1)
                        .fold(inside[0].area, |a, p| union(a, p.area));
                    return Some(Offer {
                        key: key.to_string(),
                        name: inside[0].name.clone(),
                        count,
                        area,
                    });
                }
            }
        }
        None
    }

    /// Forgets the repeats in the offered box and closes the offer.
    pub fn done(&mut self) {
        if let Some(offer) = self.offer.take() {
            self.placed
                .retain(|p| !(p.key == offer.key && inside(offer.area, p.area)));
        }
    }

    /// Never offers this kind again until `reset`.
    pub fn dismiss(&mut self, dir: Option<&Path>) {
        if let Some(offer) = &self.offer {
            self.dismissed.insert(offer.key.clone());
            self.placed.retain(|p| p.key != offer.key);
        }
        self.offer = None;
        if let Some(dir) = dir {
            let _ = self.save(dir);
        }
    }

    pub fn reset(&mut self, dir: Option<&Path>) {
        self.dismissed.clear();
        if let Some(dir) = dir {
            let _ = self.save(dir);
        }
    }

    pub fn dismissed_count(&self) -> usize {
        self.dismissed.len()
    }

    pub fn load(&mut self, dir: &Path) {
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
        self.dismissed = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
    }

    fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text: String = self.dismissed.iter().map(|k| format!("{k}\n")).collect();
        std::fs::write(dir.join(FILE), text)
    }
}

/// Whether `inner` lies wholly in `outer`.
fn inside(outer: Area, inner: Area) -> bool {
    outer.contains(inner.min()) && outer.contains(inner.max())
}

/// A name for the offered stamp, unique among `library`.
pub fn default_name(offer: &Offer, library: &[sim::Stamp]) -> String {
    let base = format!("{} group", offer.name);
    let taken = |n: &str| library.iter().any(|s| s.name() == n);
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|n| !taken(n))
        .expect("some number is free")
}

/// A click on the suggestion row or in the stamp library.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Opens the name field for the offered box.
    Save,
    /// Saves the stamp under the typed name.
    Confirm,
    /// Closes the name field and keeps the offer.
    Cancel,
    /// Never offers this kind again.
    Dismiss,
    /// Takes the nth stamp as the picked one in the library.
    Pick(usize),
    /// Picks the stamp tool with the picked stamp.
    Use,
    /// Takes the nth built-in stamp from the Build tray and places it.
    Room(usize),
    /// Opens or closes the list of stamps under the tool.
    Menu,
    /// Takes the nth stamp from that list, keeping the tool in hand.
    Choose(usize),
    /// Deletes the picked stamp and its file.
    Delete,
    /// Offers every kind again.
    Reset,
}

impl View {
    pub(crate) fn stamp_act(&mut self, world: &World, act: Act) {
        match act {
            Act::Save => {
                if let Some(offer) = &self.suggest.offer {
                    self.typed = default_name(offer, &self.stamps);
                    self.editing = Some(Field::StampName);
                }
            }
            Act::Confirm => {
                let typed = std::mem::take(&mut self.typed);
                self.editing = None;
                self.finish_naming(world, &typed);
            }
            Act::Cancel => {
                self.editing = None;
                self.typed.clear();
            }
            Act::Dismiss => {
                self.editing = None;
                let dir = self.feel_dir.clone();
                self.suggest.dismiss(dir.as_deref());
            }
            Act::Pick(i) => {
                self.stamp = i.min(self.stamps.len().saturating_sub(1));
                self.fill.restamp();
            }
            Act::Use => self.stamp_tool(),
            Act::Room(i) => {
                self.stamp = i.min(self.stamps.len().saturating_sub(1));
                self.fill.restamp();
                self.stamp_tool();
            }
            Act::Menu if self.panel == Some(Panel::StampPick) => self.panel = None,
            Act::Menu => {
                self.panel = Some(Panel::StampPick);
                self.world_page = None;
                self.site_page = None;
            }
            Act::Choose(i) => {
                self.stamp = i.min(self.stamps.len().saturating_sub(1));
                self.fill.restamp();
                self.stamp_tool();
                self.panel = None;
            }
            Act::Delete => self.delete_stamp(),
            Act::Reset => {
                let dir = self.feel_dir.clone();
                self.suggest.reset(dir.as_deref());
            }
        }
    }

    /// Captures the offered box under `typed` (or the default name).
    pub(crate) fn finish_naming(&mut self, world: &World, typed: &str) {
        let Some(offer) = self.suggest.offer.clone() else {
            return;
        };
        let name = match typed.trim() {
            "" => default_name(&offer, &self.stamps),
            t => t.to_string(),
        };
        if self.capture_as(world, offer.area, &name) {
            self.suggest.done();
        }
    }

    /// Where the player's stamps are kept, beside the other player files.
    pub(crate) fn stamp_dir(&self) -> Option<std::path::PathBuf> {
        self.feel_dir.as_ref().map(|d| d.join("stamps"))
    }

    /// Whether the picked stamp is one of the player's own.
    pub(crate) fn stamp_is_mine(&self) -> bool {
        self.stamp >= stamps::starter_count() && self.stamp < self.stamps.len()
    }

    fn delete_stamp(&mut self) {
        if !self.stamp_is_mine() {
            return;
        }
        let name = self.stamps[self.stamp].name().to_string();
        if let Some(dir) = self.stamp_dir() {
            let _ = stamps::remove(&dir, &name);
        }
        self.stamps.remove(self.stamp);
        self.stamp = self.stamp.min(self.stamps.len().saturating_sub(1));
        self.fill.restamp();
    }

    /// Gives the picked stamp a new name, in the list and on disk.
    pub(crate) fn rename_stamp(&mut self, typed: &str) {
        let name = typed.trim();
        if !self.stamp_is_mine() || name.is_empty() || self.stamps.iter().any(|s| s.name() == name)
        {
            return;
        }
        let old = self.stamps[self.stamp].clone();
        let Some(new) = sim::Stamp::new(name, old.cells().iter().cloned()) else {
            return;
        };
        if let Some(dir) = self.stamp_dir() {
            let _ = stamps::remove(&dir, old.name());
            let _ = stamps::save(&dir, &new);
        }
        self.stamps[self.stamp] = new;
        self.fill.restamp();
    }
}

/// The list under the current-stamp button: the built-in stamps grouped as
/// in the Build tray, then the player's own.
pub(crate) fn pick_page(view: &View) -> Page {
    let row = |i: usize| {
        let stamp = &view.stamps[i];
        let size = stamps::size_words(stamp);
        let mark = if i == view.stamp { "chosen" } else { "" };
        let action = Some(Action::Stamp(Act::Choose(i)));
        let flat = format!("{} {size} {mark}", stamp.name());
        Row {
            action,
            cells: vec![
                Cell::text(stamp.name()),
                Cell::text(size),
                Cell::text(mark).tone(Tone::Good),
            ],
            flat: Some((action, flat.trim_end().to_string())),
        }
    };
    let table = |rows: Vec<Row>| {
        let table = widgets::table(&[("", 240.0), ("", 120.0), ("", 60.0)], rows);
        // Only the name gives way, so the size and the mark are never cut.
        widgets::flex(widgets::flex(table, &[0], 110.0), &[1], 120.0)
    };
    let mut blocks = Vec::new();
    for (name, list) in stamps::STARTER_SECTIONS {
        blocks.push(Block::Section(name.to_string()));
        blocks.push(table(list.iter().map(|&i| row(i)).collect()));
    }
    let own = stamps::starter_count()..view.stamps.len();
    if !own.is_empty() {
        blocks.push(Block::Section("Yours".to_string()));
        blocks.push(table(own.map(row).collect()));
    }
    blocks.push(Block::Buttons(vec![widgets::button("Close", Action::Back)]));
    Page {
        blocks: widgets::frame("Choose a stamp", blocks),
    }
}

/// While the stamp list is open the map takes nothing from it, and a click
/// outside only closes it.
pub(crate) fn stamp_menu(
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<View>,
    frame: Query<&Hovered, With<SidePanel>>,
    buttons: Query<(&Hovered, &UiButton)>,
) {
    if view.panel != Some(Panel::StampPick) {
        return;
    }
    if !matches!(view.tool, Tool::Stamp | Tool::FillArea) {
        view.panel = None;
        return;
    }
    if frame.iter().any(|h| h.get()) {
        view.pointer_on_ui = true;
        return;
    }
    // A right click is a step back, which closes the list, as long as it
    // does not inspect what is under it first.
    if mouse.just_pressed(MouseButton::Right) {
        view.pointer_on_ui = true;
    }
    if mouse.just_pressed(MouseButton::Left) {
        // The button that opens the list has closed or opened it itself.
        let opener = Action::Stamp(Act::Menu);
        if !buttons.iter().any(|(h, b)| h.get() && b.0 == opener) {
            view.panel = None;
        }
        view.pointer_on_ui = true;
    }
}

/// The library page: every stamp, and what can be done with the picked one.
pub(crate) fn library_page(view: &View) -> Page {
    let rows: Vec<Row> = view
        .stamps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (w, h, d) = s.size();
            let mine = i >= stamps::starter_count();
            let tone = if i == view.stamp {
                Tone::Good
            } else {
                Tone::Normal
            };
            Row {
                action: Some(Action::Stamp(Act::Pick(i))),
                cells: vec![
                    Cell::text(s.name()).tone(tone),
                    Cell::text(format!("{w}x{h}x{d}")),
                    Cell::text(if mine { "Yours" } else { "Built in" }).tone(Tone::Dim),
                ],
                flat: None,
            }
        })
        .collect();
    let mut blocks = vec![widgets::table(
        &[("Name", 220.0), ("Size", 80.0), ("", 80.0)],
        rows,
    )];
    if let Some(stamp) = view.stamps.get(view.stamp) {
        blocks.push(Block::Section(stamp.name().to_string()));
        let mut buttons = vec![widgets::button("Use", Action::Stamp(Act::Use))];
        if view.stamp_is_mine() {
            buttons.push(widgets::button("Rename", Action::Edit(Field::StampRename)));
            buttons.push(widgets::button("Delete", Action::Stamp(Act::Delete)));
        }
        blocks.push(Block::Buttons(buttons));
        if view.editing == Some(Field::StampRename) {
            blocks.push(Block::Line(vec![Cell::new(
                Some(Action::Edit(Field::StampRename)),
                format!("Name: {}_", view.typed),
            )]));
        }
        if view.stamp_is_mine() {
            let path = view
                .stamp_dir()
                .and_then(|d| stamps::file_of(&d, stamp.name()));
            if let Some(path) = path {
                blocks.push(Block::Note(path.display().to_string(), Tone::Dim));
            }
        }
    }
    if view.suggest.dismissed_count() > 0 {
        blocks.push(Block::Buttons(vec![widgets::button(
            "Offer hints again",
            Action::Stamp(Act::Reset),
        )]));
    }
    Page {
        blocks: widgets::frame("Stamps", blocks),
    }
}

/// The words the suggestion row shows, or none with no offer. Part of what
/// the alert list compares to know when to rebuild.
pub(crate) fn offer_text(view: &View) -> Option<String> {
    let offer = view.suggest.offer.as_ref()?;
    Some(if view.editing == Some(Field::StampName) {
        format!("Stamp name: {}_", view.typed)
    } else {
        format!("{} {} placed by hand here", offer.count, offer.name)
    })
}

/// The suggestion row: what repeats, then Save as stamp and Dismiss; while
/// naming, the name field with Save and Cancel.
pub(crate) fn offer_card(commands: &mut Commands, view: &View, text: &str) -> Entity {
    let naming = view.editing == Some(Field::StampName);
    let (first, second) = if naming {
        (("Save", Act::Confirm), ("Cancel", Act::Cancel))
    } else {
        (("Save as stamp", Act::Save), ("Dismiss", Act::Dismiss))
    };
    let font = || TextFont {
        font_size: FontSize::Px(14.0),
        ..default()
    };
    let mut card = commands.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            padding: UiRect::all(Val::Px(8.0)),
            max_width: Val::Px(460.0),
            ..default()
        },
        BackgroundColor(PANEL),
    ));
    if !naming && let Some(offer) = &view.suggest.offer {
        card.insert((Hovered::default(), UiButton(Action::Goto(offer.area.min()))));
    }
    let card = card.with_child((Text::new(text.to_string()), font())).id();
    for (label, act) in [first, second] {
        let button = commands
            .spawn((
                Hovered::default(),
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(button_color(false, false)),
                UiButton(Action::Stamp(act)),
            ))
            .with_child((Text::new(label), font()))
            .id();
        commands.entity(card).add_child(button);
    }
    card
}

/// Who gets the room a placed stamp makes: those without one of its kind
/// first, then the rest, and a button that leaves it to Housing.
pub(crate) fn assign_page(world: &World, view: &View) -> Page {
    let office = view
        .pending
        .as_ref()
        .is_some_and(|p| p.kind == ZoneKind::Office);
    let (first, rest) = assign_order(world, office);
    let rows: Vec<Row> = first
        .iter()
        .map(|&id| (id, false))
        .chain(rest.iter().map(|&id| (id, true)))
        .map(|(id, has)| Row {
            action: Some(Action::StampOwner(Some(id))),
            cells: vec![
                Cell::text(crate::pages::name_of(world, id)),
                Cell::text(match (has, office) {
                    (false, _) => "",
                    (true, true) => "Has an office",
                    (true, false) => "Has a bedroom",
                })
                .tone(Tone::Dim),
            ],
            flat: None,
        })
        .collect();
    let mut blocks = Vec::new();
    if !rows.is_empty() {
        blocks.push(widgets::table(&[("Name", 220.0), ("", 120.0)], rows));
    }
    blocks.push(Block::Buttons(vec![
        widgets::button("Leave for Housing", Action::StampOwner(None)),
        widgets::button("Cancel", Action::Back),
    ]));
    Page {
        blocks: widgets::frame("Assign to", blocks),
    }
}

/// The citizens without a room of the kind first, then those with one.
pub(crate) fn assign_order(world: &World, office: bool) -> (Vec<CitizenId>, Vec<CitizenId>) {
    let (rest, first): (Vec<_>, Vec<_>) = crate::hud::citizen_lines(world, false)
        .into_iter()
        .map(|(id, _)| id)
        .partition(|&id| {
            if office {
                world.office_of(id).is_some()
            } else {
                world.bedroom_of(id).is_some()
            }
        });
    (first, rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_view;

    fn at(x: i32, y: i32) -> Area {
        Area::single(Pos::new(x, y, 0))
    }

    fn bed(x: i32, y: i32) -> Command {
        Command::PlanFurniture {
            area: at(x, y),
            furniture: Furniture::Bed,
        }
    }

    fn table(x: i32, y: i32) -> Command {
        Command::PlanFurniture {
            area: at(x, y),
            furniture: Furniture::Table,
        }
    }

    fn room(x: i32, y: i32) -> Command {
        Command::SetZone {
            area: at(x, y),
            zone: Some(ZoneKind::Bedroom),
        }
    }

    /// A box of three revealed floor tiles in a row, with a stockpile on it.
    fn stockpile_box(world: &mut World) -> Area {
        let (w, h, d) = world.map().size();
        let free = (0..d)
            .flat_map(|z| (0..h).flat_map(move |y| (0..w - 2).map(move |x| Pos::new(x, y, z))))
            .find(|&p| {
                (0..3).all(|i| {
                    world
                        .map()
                        .get(p.offset(i, 0, 0))
                        .is_some_and(|t| t.revealed() && t.shape() == sim::Shape::Floor)
                })
            })
            .expect("some floor");
        let area = Area::new(free, free.offset(2, 0, 0));
        world.submit(Command::SetStockpile { area, on: true });
        world.apply_pending();
        area
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rl-suggest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn place(s: &mut Suggest, n: i32, make: fn(i32, i32) -> Command) {
        for i in 0..n {
            s.note(1, &make(i, 0), false);
        }
    }

    #[test]
    fn six_beds_offer_and_five_do_not() {
        let mut s = Suggest::default();
        place(&mut s, 5, bed);
        assert_eq!(s.offer, None);
        s.note(1, &bed(5, 0), false);
        let offer = s.offer.expect("six beds");
        assert_eq!(offer.count, 6);
        assert_eq!(offer.area, Area::new(Pos::new(0, 0, 0), Pos::new(5, 0, 0)));
    }

    #[test]
    fn bedrooms_need_six_too() {
        let mut s = Suggest::default();
        place(&mut s, 5, room);
        assert_eq!(s.offer, None);
        s.note(1, &room(5, 0), false);
        assert!(s.offer.is_some());
    }

    #[test]
    fn other_pieces_need_four_not_three() {
        let mut s = Suggest::default();
        place(&mut s, 3, table);
        assert_eq!(s.offer, None);
        s.note(1, &table(3, 0), false);
        assert_eq!(s.offer.map(|o| o.count), Some(4));
    }

    #[test]
    fn spread_wider_than_the_box_does_not_offer() {
        let mut s = Suggest::default();
        for x in [0, 3, 6, 11] {
            s.note(1, &table(x, 0), false);
        }
        assert_eq!(s.offer, None);
        s.note(1, &table(9, 0), false);
        assert_eq!(s.offer.map(|o| o.count), Some(4));
    }

    #[test]
    fn repeats_on_one_tile_count_once() {
        let mut s = Suggest::default();
        for _ in 0..8 {
            s.note(1, &table(0, 0), false);
        }
        assert_eq!(s.offer, None);
    }

    #[test]
    fn stamps_and_other_commands_do_not_count() {
        let mut s = Suggest::default();
        let stamp = sim::Stamp::from_text("stamp T\nlevel 0\nm\n").unwrap();
        for _ in 0..8 {
            s.note(
                1,
                &Command::PlaceStamp {
                    stamp: stamp.clone(),
                    at: Pos::new(0, 0, 0),
                    priority: sim::Priority::new(3),
                    blueprint: false,
                    owner: None,
                    material: None,
                },
                false,
            );
        }
        assert_eq!(s.offer, None);
        assert!(s.placed.is_empty());
    }

    #[test]
    fn a_brush_stroke_makes_one_bedroom_but_a_drag_makes_one_bed_a_tile() {
        let mut s = Suggest::default();
        s.note(1, &room(0, 0), false);
        for x in 1..8 {
            s.note(1, &room(x, 0), true);
        }
        assert!(s.placed.len() == 1);
        s.note(
            1,
            &Command::PlanFurniture {
                area: Area::new(Pos::new(0, 1, 0), Pos::new(5, 1, 0)),
                furniture: Furniture::Bed,
            },
            false,
        );
        assert_eq!(s.offer.map(|o| o.count), Some(6));
    }

    #[test]
    fn a_new_world_forgets_the_repeats() {
        let mut s = Suggest::default();
        place(&mut s, 3, table);
        s.note(2, &table(3, 0), false);
        assert_eq!(s.offer, None);
    }

    #[test]
    fn dismiss_persists_and_suppresses_until_reset() {
        let dir = temp("dismiss");
        let mut s = Suggest::default();
        place(&mut s, 4, table);
        assert!(s.offer.is_some());
        s.dismiss(Some(&dir));
        assert_eq!(s.offer, None);
        place(&mut s, 6, table);
        assert_eq!(s.offer, None);
        place(&mut s, 6, bed);
        assert!(s.offer.is_some());

        let mut later = Suggest::default();
        later.load(&dir);
        assert_eq!(later.dismissed_count(), 1);
        place(&mut later, 6, table);
        assert_eq!(later.offer, None);

        later.reset(Some(&dir));
        place(&mut later, 4, table);
        assert!(later.offer.is_some());
        let mut again = Suggest::default();
        again.load(&dir);
        assert_eq!(again.dismissed_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_as_stamp_names_then_captures_the_offered_box() {
        let mut sim = crate::new_sim(1, crate::AREA);
        let mut view = test_view();
        let area = stockpile_box(&mut sim.world);
        view.suggest.offer = Some(Offer {
            key: "table".into(),
            name: "Table".into(),
            count: 4,
            area,
        });
        let n = view.stamps.len();
        view.stamp_act(&sim.world, Act::Save);
        assert_eq!(view.editing, Some(Field::StampName));
        assert_eq!(view.typed, "Table group");
        view.typed = "Pantry".into();
        view.stamp_act(&sim.world, Act::Confirm);
        assert_eq!(view.stamps.len(), n + 1);
        assert_eq!(view.stamps[n].name(), "Pantry");
        assert_eq!(view.stamps[n].size(), (3, 1, 1));
        assert_eq!(view.suggest.offer, None);
        assert_eq!(view.editing, None);
    }

    #[test]
    fn cancel_keeps_the_offer_and_dismiss_clears_it() {
        let sim = crate::new_sim(1, crate::AREA);
        let mut view = test_view();
        view.suggest.offer = Some(Offer {
            key: "table".into(),
            name: "Table".into(),
            count: 4,
            area: at(4, 4),
        });
        view.stamp_act(&sim.world, Act::Save);
        view.stamp_act(&sim.world, Act::Cancel);
        assert!(view.suggest.offer.is_some());
        assert_eq!(view.editing, None);
        view.stamp_act(&sim.world, Act::Dismiss);
        assert_eq!(view.suggest.offer, None);
        assert_eq!(view.suggest.dismissed_count(), 1);
    }

    #[test]
    fn library_rename_and_delete_round_trip() {
        let sim = crate::new_sim(1, crate::AREA);
        let dir = temp("library");
        let mut view = test_view();
        view.feel_dir = Some(dir.clone());
        let mut world = sim.world;
        let area = stockpile_box(&mut world);
        assert!(view.capture_as(&world, area, "Pantry"));
        let mine = view.stamp;
        let files = dir.join("stamps");
        assert_eq!(stamps::load_dir(&files).len(), 1);

        view.rename_stamp("Larder");
        assert_eq!(view.stamps[mine].name(), "Larder");
        let on_disk = stamps::load_dir(&files);
        assert_eq!(on_disk.len(), 1);
        assert_eq!(on_disk[0].name(), "Larder");
        let page = library_page(&view).flatten();
        assert!(page.iter().any(|r| r[0].1.contains("larder")));

        view.stamp_act(&world, Act::Delete);
        assert_eq!(view.stamps.len(), stamps::starter_count());
        assert!(stamps::load_dir(&files).is_empty());

        view.stamp_act(&world, Act::Pick(0));
        view.stamp_act(&world, Act::Delete);
        assert_eq!(view.stamps.len(), stamps::starter_count());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
