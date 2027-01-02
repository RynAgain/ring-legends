//! The inspector in the right column: the selected citizen, with tabs.

use super::{Block, Cell, Page, Tone, render, theme, widgets};
use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum CardTab {
    /// The person in words.
    #[default]
    Who,
    Needs,
    Work,
    Kin,
    Gear,
    Life,
}

impl CardTab {
    pub(crate) const ALL: [CardTab; 6] = [
        CardTab::Who,
        CardTab::Needs,
        CardTab::Work,
        CardTab::Kin,
        CardTab::Gear,
        CardTab::Life,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            CardTab::Who => "Who",
            CardTab::Needs => "Needs",
            CardTab::Work => "Work",
            CardTab::Kin => "Kin",
            CardTab::Gear => "Gear",
            CardTab::Life => "Life",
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
/// Letters and lines there is room for beside the drawing of a person.
const BESIDE_FIT: usize = 16;
const BESIDE_LINES: usize = 6;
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

/// The citizen's page: name and close, a drawing of them and how they are
/// now, the tabs, then the open tab.
pub(crate) fn citizen_page(sim: &Sim, view: &View) -> Option<Page> {
    let card = hud::card(sim, view)?;
    let id = view.selected?;
    let citizen = sim.world.citizens().get(id)?;
    let mut name = Cell::text(card.name.clone());
    name.tint = Some(NAME_TINT);
    let mut head = vec![name];
    // Lived as, they are neither followed nor entered.
    if view.first_person.is_none() {
        if sim.world.may_play(id) {
            head.push(Cell::new(Some(Action::FirstPerson), "First person"));
        }
        head.push(Cell::new(Some(Action::ToggleFollow), "Follow"));
    }
    head.push(Cell::new(Some(Action::CloseCard), "<"));
    let look = crate::systems::citizen_look_now(&sim.world, id, citizen);
    let told = peoplelore::told(sim, id, citizen, &look);
    // Beside the drawing when it all goes there, so the tabs come sooner.
    let beside = wrap(&format!("{}\n{}", card.who, card.state), BESIDE_FIT);
    let below = beside.len() > BESIDE_LINES;
    let drawing = Cell::text(if below {
        String::new()
    } else {
        beside.join(" \n")
    });
    let mut blocks = vec![
        Block::Line(head),
        Block::Line(vec![drawing.icon(crate::render::icons::Icon::person(look))]),
    ];
    if below {
        notes_of(&mut blocks, &card.who, Tone::Normal);
        notes_of(&mut blocks, &card.state, Tone::Normal);
    }
    for (text, tone) in [
        (&card.record, Tone::Warn),
        (&card.injuries, Tone::Bad),
        (&card.debug, Tone::Dim),
    ] {
        notes_of(&mut blocks, text, tone);
    }
    blocks.push(tabs(
        &CardTab::ALL.map(|t| (t.name(), Action::CardTab(t), view.card_tab == t)),
    ));
    match view.card_tab {
        CardTab::Who => who_tab(&mut blocks, &told),
        CardTab::Needs => needs_tab(&mut blocks, &card),
        CardTab::Work => work_tab(&mut blocks, sim, view, &card),
        CardTab::Kin => kin_tab(&mut blocks, &card, &told),
        CardTab::Gear => gear_tab(&mut blocks, sim, id, &card),
        CardTab::Life => life_tab(&mut blocks, &told),
    }
    Some(Page {
        blocks: fitted(blocks),
    })
}

fn who_tab(blocks: &mut Vec<Block>, told: &peoplelore::Told) {
    for (i, text) in told.about.iter().enumerate() {
        if i > 0 {
            notes(blocks, "", Tone::Normal);
        }
        notes(blocks, text, Tone::Normal);
    }
}

fn kin_tab(blocks: &mut Vec<Block>, card: &hud::Card, told: &peoplelore::Told) {
    notes_of(blocks, &card.kin, Tone::Normal);
    for (title, names) in ["Children", "Children gone"].iter().zip(&told.children) {
        if !names.is_empty() {
            notes(
                blocks,
                &format!("{title}: {}", names.join(", ")),
                Tone::Normal,
            );
        }
    }
    notes_of(blocks, &card.bonds, Tone::Normal);
}

fn life_tab(blocks: &mut Vec<Block>, told: &peoplelore::Told) {
    for step in &told.life {
        notes(blocks, step, Tone::Normal);
    }
    if told.life.is_empty() {
        blocks.push(Block::Empty("Nothing is known".into()));
    }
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
    notes_of(blocks, &card.nature, Tone::Normal);
    notes_of(blocks, &card.faith, Tone::Normal);
    notes_of(blocks, &card.show, Tone::Normal);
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

/// The ring button's words, or none when the ring is out of reach.
pub(crate) fn ring_label(world: &World, id: CitizenId) -> Option<String> {
    if world.ring_grips(id) {
        Some("Wrench off the First Star".to_string())
    } else if world.first_star().wearer == Some(id) {
        Some("Take off the First Star".to_string())
    } else if world.ring_free() {
        Some("Put on the First Star".to_string())
    } else {
        None
    }
}

fn gear_tab(blocks: &mut Vec<Block>, sim: &Sim, id: CitizenId, card: &hud::Card) {
    let bedless = card.bedroom.ends_with("none");
    notes_of(
        blocks,
        &card.clothes,
        if card.tattered {
            Tone::Warn
        } else {
            Tone::Normal
        },
    );
    notes_of(
        blocks,
        &card.winter_clothes,
        if card.no_winter_clothes {
            Tone::Warn
        } else {
            Tone::Normal
        },
    );
    let worn = sim
        .world
        .citizens()
        .get(id)
        .map_or(&[][..], |c| &c.arms.worn);
    if !worn.is_empty() {
        let worn: Vec<String> = worn
            .iter()
            .map(|w| {
                let gem = sim.world.gem_in_gear(id, w.kind);
                made_item(w.material, w.kind) + &set_with(gem)
            })
            .collect();
        notes(blocks, &format!("Armed: {}", worn.join(", ")), Tone::Normal);
    }
    notes_of(blocks, &card.things, Tone::Normal);
    notes_of(
        blocks,
        &card.bedroom,
        if bedless { Tone::Warn } else { Tone::Normal },
    );
    jewel_rows(blocks, &sim.world, id);
    blocks.push(Block::Section("Magic".into()));
    let bare = blocks.len();
    notes_of(blocks, &card.ring, Tone::Normal);
    notes_of(blocks, &card.curse, Tone::Warn);
    if let Some(label) = ring_label(&sim.world, id) {
        blocks.push(Block::Line(vec![Cell::new(Some(Action::WearRing), label)]));
    }
    charm_rows(blocks, &sim.world, id);
    if blocks.len() == bare {
        blocks.push(Block::Empty("Untouched".into()));
    }
}

/// Free magic items shown to wear at most, nearest first.
const WEAR_LISTED: usize = 6;

fn charm_name(world: &World, item: ItemId) -> Option<String> {
    let i = world.items().get(item)?;
    Some(made_item(i.material, i.kind))
}

/// The plain jewellery the citizen wears with a button to take each off,
/// then what lies free that they could put on.
fn jewel_rows(blocks: &mut Vec<Block>, world: &World, id: CitizenId) {
    let Some(c) = world.citizens().get(id) else {
        return;
    };
    let name = |item| hud::item_text(world, item);
    let worn = world.jewels_of(id).iter().map(|&item| {
        let label = format!("Take off {}", name(item));
        (Action::TakeOffJewel(id, item), label)
    });
    let mut free: Vec<_> = world
        .items()
        .iter()
        .filter(|&(item, i)| i.kind.is_jewellery() && world.can_wear_jewel(id, item))
        .map(|(item, i)| (away(i.at, c.pos), item))
        .collect();
    free.sort_by_key(|&(d, _)| d);
    let free = free.into_iter().take(WEAR_LISTED).map(|(_, item)| {
        let label = format!("Wear {}", name(item));
        (Action::WearJewel(id, item), label)
    });
    let rows: Vec<_> = worn.chain(free).collect();
    if !rows.is_empty() {
        blocks.push(Block::Section("Jewellery".into()));
    }
    for (action, label) in rows {
        blocks.push(Block::Line(vec![Cell::new(Some(action), label)]));
    }
}

fn away(a: sim::Pos, b: sim::Pos) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs() + (a.z - b.z).abs()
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
        .map(|(item, i)| (away(i.at, c.pos), item))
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
        notes(
            blocks,
            "Two magic rings worn: take one off first",
            Tone::Warn,
        );
    }
    if full[1] {
        notes(blocks, "A magic amulet worn: take it off first", Tone::Warn);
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
    // First person has a page of its own, and laying out this one unseen costs.
    let page = (view.first_person.is_none())
        .then(|| page(&sim, &view))
        .flatten();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_view;
    use std::mem::{Discriminant, discriminant};

    /// Every tab of a page in one: its words in a row and what it can do.
    fn whole(sim: &Sim, view: &mut View) -> (String, Vec<Discriminant<Action>>) {
        let (mut words, mut can) = (String::new(), Vec::new());
        for tab in CardTab::ALL {
            view.card_tab = tab;
            let page = page(sim, view).expect("a page");
            for (action, said) in page.flatten().into_iter().flatten() {
                words += &said;
                words.push(' ');
                can.extend(action.map(|a| discriminant(&a)));
            }
        }
        (words, can)
    }

    #[test]
    fn all_the_card_knows_and_lets_you_do_is_on_the_page() {
        let mut sim = new_sim(3, AREA);
        sim.world.fill_for_tests(40);
        let ids: Vec<_> = sim.world.citizens().iter().map(|(id, _)| id).collect();
        let mut view = test_view();
        view.debug = true;
        for &id in &ids {
            view.selected = Some(id);
            let card = hud::card(&sim, &view).unwrap();
            let (words, can) = whole(&sim, &mut view);
            for text in [
                &card.name,
                &card.who,
                &card.state,
                &card.record,
                &card.injuries,
                &card.kin,
                &card.bonds,
                &card.mood,
                &card.thoughts,
                &card.ring,
                &card.curse,
                &card.faith,
                &card.show,
                &card.bedroom,
                &card.clothes,
                &card.winter_clothes,
                &card.things,
                &card.skills,
                &card.fame,
                &card.nature,
                &card.debug,
            ] {
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                assert!(words.contains(&text), "{text:?} is not on {words}");
            }
            for (need, _, word) in card.needs {
                assert!(words.contains(hud::need_title(need)) && words.contains(word));
            }
            let labor = LABORS[0].0;
            for action in [
                Action::ToggleFollow,
                Action::CloseCard,
                Action::CardTab(CardTab::Who),
                Action::WorkCell(id, labor),
                Action::ToggleDoctor,
            ] {
                assert!(can.contains(&discriminant(&action)), "{action:?}");
            }
            let may = can.contains(&discriminant(&Action::FirstPerson));
            assert_eq!(may, sim.world.may_play(id));
        }
    }

    #[test]
    fn lived_as_a_citizen_has_the_same_page_but_for_going_in_and_following() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        let id = View::adults(&sim.world)[0];
        view.selected = Some(id);
        let (fort, can) = whole(&sim, &mut view);
        view.first_person = Some(id);
        let (own, may) = whole(&sim, &mut view);
        assert_eq!(fort.replace("First person Follow ", ""), own);
        assert_eq!(can.len(), may.len() + 2 * CardTab::ALL.len());
    }
}
