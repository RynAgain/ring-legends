//! The inspector in the right column: the selected citizen, with tabs.

use super::{Block, Cell, Page, Tone, render, theme, widgets};
use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum CardTab {
    #[default]
    Status,
    Needs,
    Work,
    Mind,
    Magic,
}

impl CardTab {
    pub(crate) const ALL: [CardTab; 5] = [
        CardTab::Status,
        CardTab::Needs,
        CardTab::Work,
        CardTab::Mind,
        CardTab::Magic,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            CardTab::Status => "Status",
            CardTab::Needs => "Needs",
            CardTab::Work => "Work",
            CardTab::Mind => "Mind",
            CardTab::Magic => "Magic",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ShopTab {
    #[default]
    Orders,
    Workers,
    Setup,
}

impl ShopTab {
    pub(crate) const ALL: [ShopTab; 3] = [ShopTab::Orders, ShopTab::Workers, ShopTab::Setup];

    pub(crate) fn name(self) -> &'static str {
        match self {
            ShopTab::Orders => "Orders",
            ShopTab::Workers => "Workers",
            ShopTab::Setup => "Setup",
        }
    }
}

/// Letters a line of words holds before the frame is full.
const LINE_FIT: usize = 38;
const NAME_TINT: Color = Color::srgb(1.0, 0.9, 0.55);

/// A tab strip whose tabs are only as wide as their names.
pub(crate) fn tabs(tabs: &[(&str, Action, bool)]) -> Block {
    match widgets::tab_strip(tabs) {
        Block::Buttons(cells) => Block::Buttons(
            cells
                .into_iter()
                .map(|c| {
                    let wide = c.label.len() as f32 * theme::LETTER + 2.0 * theme::PAD_X;
                    c.width(wide)
                })
                .collect(),
        ),
        other => other,
    }
}

/// The page of the inspector: the selected citizen's. A map site's page
/// opens in its own window, see `float`.
pub(crate) fn page(sim: &Sim, view: &View) -> Option<Page> {
    citizen_page(sim, view)
}

/// Words cut into lines that fit the frame, at the spaces.
pub(crate) fn wrap(text: &str, fit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut now = String::new();
        for word in line.split_whitespace() {
            if !now.is_empty() && now.len() + 1 + word.len() > fit {
                lines.push(std::mem::take(&mut now));
            }
            if !now.is_empty() {
                now.push(' ');
            }
            now += word;
        }
        if !now.is_empty() {
            lines.push(now);
        }
    }
    lines
}

/// Every note of the blocks cut to fit the frame.
pub(crate) fn fitted(blocks: Vec<Block>) -> Vec<Block> {
    blocks
        .into_iter()
        .flat_map(|block| match block {
            Block::Note(text, tone) if text.len() > LINE_FIT => wrap(&text, LINE_FIT)
                .into_iter()
                .map(|part| Block::Note(part, tone))
                .collect(),
            other => vec![other],
        })
        .collect()
}

fn notes(blocks: &mut Vec<Block>, text: &str, tone: Tone) {
    blocks.push(Block::Note(text.to_string(), tone));
}

/// The citizen's page: name and close, the tabs, then the open tab.
pub(crate) fn citizen_page(sim: &Sim, view: &View) -> Option<Page> {
    let card = hud::card(sim, view)?;
    let mut name = Cell::text(card.name.clone());
    name.tint = Some(NAME_TINT);
    let mut head = vec![
        name,
        Cell::new(Some(Action::ToggleFollow), "Follow"),
        Cell::new(Some(Action::CloseCard), "<"),
    ];
    if view.selected.is_some_and(|id| sim.world.may_play(id)) {
        head.insert(1, Cell::new(Some(Action::FirstPerson), "First person"));
    }
    let mut blocks = vec![
        Block::Line(head),
        tabs(&CardTab::ALL.map(|t| (t.name(), Action::CardTab(t), view.card_tab == t))),
    ];
    match view.card_tab {
        CardTab::Status => status_tab(&mut blocks, &card),
        CardTab::Needs => needs_tab(&mut blocks, &card),
        CardTab::Work => work_tab(&mut blocks, sim, view, &card),
        CardTab::Mind => mind_tab(&mut blocks, &card),
        CardTab::Magic => magic_tab(&mut blocks, sim, view, &card),
    }
    Some(Page {
        blocks: fitted(blocks),
    })
}

fn status_tab(blocks: &mut Vec<Block>, card: &hud::Card) {
    for (text, tone) in [
        (&card.who, Tone::Normal),
        (&card.state, Tone::Normal),
        (&card.record, Tone::Warn),
        (&card.injuries, Tone::Bad),
        (&card.kin, Tone::Normal),
        (&card.bonds, Tone::Normal),
    ] {
        notes_of(blocks, text, tone);
    }
    let bedless = card.bedroom.ends_with("none");
    notes_of(
        blocks,
        &card.bedroom,
        if bedless { Tone::Warn } else { Tone::Normal },
    );
    notes_of(
        blocks,
        &card.clothes,
        if card.tattered {
            Tone::Warn
        } else {
            Tone::Normal
        },
    );
    notes_of(blocks, &card.debug, Tone::Dim);
}

fn notes_of(blocks: &mut Vec<Block>, text: &str, tone: Tone) {
    for line in text.lines().filter(|l| !l.is_empty()) {
        notes(blocks, line, tone);
    }
}

fn needs_tab(blocks: &mut Vec<Block>, card: &hud::Card) {
    for &(need, left, word) in &card.needs {
        let color = need_color(left);
        let mut bar = widgets::bar(left, Tone::Normal, 150.0);
        bar.tint = Some(color);
        let mut said = Cell::text(word);
        said.tint = Some(color);
        blocks.push(Block::Line(vec![
            Cell::text(hud::need_title(need)).width(60.0),
            bar,
            said,
        ]));
    }
    notes_of(blocks, &card.mood, Tone::Normal);
    notes_of(blocks, &card.thoughts, Tone::Normal);
}

/// The bar colour band for how much of a need is left: green, amber,
/// orange, red.
pub(crate) fn need_color(left: f32) -> Color {
    match left {
        l if l > 0.7 => Color::srgb_u8(90, 200, 90),
        l if l > 0.45 => Color::srgb_u8(215, 190, 60),
        l if l > 0.2 => Color::srgb_u8(225, 130, 40),
        _ => Color::srgb_u8(210, 55, 55),
    }
}

fn work_tab(blocks: &mut Vec<Block>, sim: &Sim, view: &View, card: &hud::Card) {
    blocks.push(Block::Section("Skills".into()));
    notes_of(blocks, &card.skills, Tone::Normal);
    notes_of(blocks, &card.fame, Tone::Normal);
    let Some(id) = view.selected else {
        return;
    };
    blocks.push(Block::Section("Labors (priority 1 first, 7 last)".into()));
    let cells: Vec<Cell> = LABORS
        .iter()
        .filter_map(|&(labor, _)| {
            let label = labor_label(&sim.world, id, labor)?;
            let mut cell = Cell::new(Some(Action::WorkCell(id, labor)), label);
            cell.alt = Some(Action::WorkCellLower(id, labor));
            Some(cell)
        })
        .collect();
    let rows = cells
        .chunks(2)
        .map(|pair| super::Row {
            action: None,
            cells: pair.to_vec(),
            flat: None,
        })
        .collect();
    blocks.push(widgets::table(&[("", 170.0), ("", 170.0)], rows));
    if let Some(c) = sim.world.citizens().get(id) {
        let label = format!("[{}] Doctor", if c.doctor { "x" } else { " " });
        blocks.push(Block::Line(vec![Cell::new(
            Some(Action::ToggleDoctor),
            label,
        )]));
    }
}

fn mind_tab(blocks: &mut Vec<Block>, card: &hud::Card) {
    notes_of(blocks, &card.nature, Tone::Normal);
    notes_of(blocks, &card.faith, Tone::Normal);
    notes_of(blocks, &card.show, Tone::Normal);
}

/// The ring button's words, or none when the ring is out of reach.
pub(crate) fn ring_label(world: &World, id: CitizenId) -> Option<String> {
    if world.ring_grips(id) {
        Some("Wrench off The One".to_string())
    } else if world.the_one().wearer == Some(id) {
        Some("Take off The One".to_string())
    } else if world.ring_free() {
        Some("Put on The One".to_string())
    } else {
        None
    }
}

fn magic_tab(blocks: &mut Vec<Block>, sim: &Sim, view: &View, card: &hud::Card) {
    notes_of(blocks, &card.ring, Tone::Normal);
    notes_of(blocks, &card.curse, Tone::Warn);
    if let Some(label) = view.selected.and_then(|id| ring_label(&sim.world, id)) {
        blocks.push(Block::Line(vec![Cell::new(Some(Action::WearRing), label)]));
    }
    if let Some(id) = view.selected {
        charm_rows(blocks, &sim.world, id);
    }
    if blocks.len() == 2 {
        blocks.push(Block::Empty("Untouched".into()));
    }
}

/// Free magic items shown to wear at most, nearest first.
const WEAR_LISTED: usize = 6;

fn charm_name(world: &World, item: ItemId) -> Option<String> {
    let i = world.items().get(item)?;
    Some(format!(
        "{} {}",
        crate::render::made_of(i.material),
        item_name(i.kind)
    ))
}

/// The magic the citizen wears with a button to take each off, then the
/// free rings and amulets they could put on.
fn charm_rows(blocks: &mut Vec<Block>, world: &World, id: CitizenId) {
    let Some(c) = world.citizens().get(id) else {
        return;
    };
    if !c.charms.is_empty() {
        blocks.push(Block::Section("Worn".into()));
    }
    for &item in &c.charms {
        let (Some(name), Some(magic)) = (
            charm_name(world, item),
            world.items().get(item).and_then(|i| i.magic),
        ) else {
            continue;
        };
        blocks.push(Block::Line(vec![Cell::new(
            Some(Action::TakeOffMagic(id, item)),
            format!("Take off {name}"),
        )]));
        notes(blocks, &magic.describe(), Tone::Normal);
    }
    let mut free: Vec<_> = world
        .items()
        .iter()
        .filter(|(item, i)| {
            i.magic.is_some()
                && i.carrier.is_none()
                && matches!(i.kind, ItemKind::MagicRing | ItemKind::Amulet)
                && world.items_at(i.at).contains(item)
        })
        .map(|(item, i)| {
            let d = (i.at.x - c.pos.x).abs() + (i.at.y - c.pos.y).abs() + (i.at.z - c.pos.z).abs();
            (d, item)
        })
        .collect();
    free.sort_by_key(|&(d, _)| d);
    if free.is_empty() {
        return;
    }
    blocks.push(Block::Section("Free to wear".into()));
    let mut full = [false; 2];
    let mut listed = 0;
    for &(_, item) in &free {
        let Some(i) = world.items().get(item) else {
            continue;
        };
        if !world.can_wear(id, item) {
            full[usize::from(i.kind == ItemKind::Amulet)] = true;
            continue;
        }
        if listed == WEAR_LISTED {
            continue;
        }
        listed += 1;
        let (Some(name), Some(magic)) = (charm_name(world, item), i.magic) else {
            continue;
        };
        blocks.push(Block::Line(vec![Cell::new(
            Some(Action::WearMagic(id, item)),
            format!("Wear {name}"),
        )]));
        notes(blocks, &magic.describe(), Tone::Normal);
    }
    if full[0] {
        notes(blocks, "Two rings worn: take one off first", Tone::Warn);
    }
    if full[1] {
        notes(blocks, "An amulet worn: take it off first", Tone::Warn);
    }
}

/// Fills the inspector from what is open, or hides it.
pub(crate) fn panel(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    layout: Res<ui::shell::Layout>,
    mut shown: Local<(render::Shown, Option<String>)>,
    mut frame: Query<&mut Node, With<CardPanel>>,
    mut list: Query<(Entity, &mut scroll::Scroll), With<ui::shell::CardList>>,
) {
    let (Ok(mut node), Ok((entity, mut bar))) = (frame.single_mut(), list.single_mut()) else {
        return;
    };
    let page = page(&sim, &view);
    let display = if page.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    let Some(page) = page else {
        return;
    };
    let key = format!("{:?}{:?}{:?}", page.title(), view.card_tab, view.shop_tab);
    if shown.1.as_ref() != Some(&key) {
        bar.bar.move_to(0.0);
    }
    render::sync(
        &mut commands,
        entity,
        &mut shown.0,
        page.lines_in(layout.card_room()),
        false,
        None,
    );
    shown.1 = Some(key);
}
