//! The pages the side panel opens when a workshop or a bedroom is clicked
//! on the map, and the order their citizen lists come in.

use super::*;
use crate::ui::inspector::{self, ShopTab};
use crate::ui::{Block, Cell, Page, Tone, widgets};
use sim::{BenchStock, Wait, WriteKind};
use std::cmp::Reverse;

/// Citizens listed on a page: those allowed at no workshop (or with no
/// bedroom) first, then everyone else.
pub(crate) type Sections = (Vec<CitizenId>, Vec<CitizenId>);

/// Who could work a bench: the unassigned first (allowed at no workshop),
/// then the rest, each section with the best crafter first and ties by id.
#[cfg(test)]
pub(crate) fn worker_sections(world: &World) -> Sections {
    sections_for(world, Labors::CRAFTING)
}

/// [`worker_sections`] ranked by the skill of `labor`.
fn sections_for(world: &World, labor: Labors) -> Sections {
    let assigned = |id: CitizenId| world.workshops().values().any(|w| w.allowed.contains(&id));
    let mut crafters: Vec<(CitizenId, u8)> = world
        .citizens()
        .iter()
        .filter(|&(id, _)| world.allowed_labors(id).contains(labor))
        .map(|(id, c)| (id, c.skills.level(labor)))
        .collect();
    crafters.sort_by_key(|&(id, level)| (Reverse(level), id));
    let (rest, unassigned): (Vec<_>, Vec<_>) =
        crafters.into_iter().partition(|&(id, _)| assigned(id));
    (
        unassigned.into_iter().map(|(id, _)| id).collect(),
        rest.into_iter().map(|(id, _)| id).collect(),
    )
}

/// Everyone, in the order the citizens panel lists them, with those who
/// have no bedroom first.
pub(crate) fn sleeper_sections(world: &World) -> Sections {
    let (rest, unassigned): (Vec<_>, Vec<_>) = hud::citizen_lines(world, false)
        .into_iter()
        .map(|(id, _)| id)
        .partition(|&id| world.bedroom_of(id).is_some());
    (unassigned, rest)
}

/// The cells of a site page, flat.
#[cfg(test)]
pub(crate) fn site_page_lines(world: &World, view: &View, page: hud::SitePage) -> Vec<PanelLine> {
    site_page_rows(world, view, page)
        .into_iter()
        .flatten()
        .collect()
}

/// The rows of a site page; a workshop's hold several cells.
pub(crate) fn site_page_rows(world: &World, view: &View, page: hud::SitePage) -> Vec<PanelRow> {
    let lines = match page {
        hud::SitePage::Workshop(at) => {
            return with_back(workshop_rows(world, view, at));
        }
        hud::SitePage::Lever(at) => lever_page(world, view, at),
        hud::SitePage::Piston(at) => piston_page(world, at),
        hud::SitePage::Gate(at) => gate_page(world, at),
        hud::SitePage::Sink(at) => sink_page(world, at),
        hud::SitePage::Engine(at) => engine_page(world, view, at),
        hud::SitePage::Power(at) => power_page(world, at),
        hud::SitePage::Chest(at) => chest_page(world, at),
        hud::SitePage::Bedroom(zone) => bedroom_page(world, zone),
        hud::SitePage::Bodies(at) => bodies_page(world, at),
        hud::SitePage::Grave(at) => grave_page(world, at),
        hud::SitePage::Library(_) => Vec::new(),
        hud::SitePage::Zone(zone) => zone_page(world, zone),
        hud::SitePage::Warehouse(zone) => warehouse_page(world, view, zone),
        hud::SitePage::Farm(at) => farm_page(world, at),
        hud::SitePage::Store(at) => return with_back(store_page(world, at)),
        hud::SitePage::Book(book) => book_page(world, book),
        hud::SitePage::Beast(great, witness) => beast_page(world, great, witness),
    };
    let mut rows: Vec<_> = match page {
        hud::SitePage::Library(zone) => library_rows(world, zone),
        _ => lines.into_iter().map(one).collect(),
    };
    if let Some(at) = page.zone().and_then(|id| store_in(world, view, id)) {
        rows.extend(bin_rows(world, at));
    }
    with_back(rows)
}

/// The stockpile tile whose store the page of room `id` shows: the one
/// clicked. A warehouse is all one store, so there any of its tiles will do.
fn store_in(world: &World, view: &View, id: sim::ZoneId) -> Option<Pos> {
    let zone = world.zones().get(id)?;
    let inside = |p: &Pos| zone.area.contains(*p) && world.stockpile().contains(p);
    view.store_at.filter(inside).or_else(|| {
        let any = || world.stockpile().iter().copied().find(inside);
        (zone.kind == sim::ZoneKind::Warehouse).then(any)?
    })
}

/// Headings of a workshop's rows, and the tab each one's rows live under.
const SHOP_HEADS: [(&str, ShopTab); 7] = [
    ("Making", ShopTab::Orders),
    ("Build queue", ShopTab::Orders),
    ("Keep", ShopTab::Orders),
    ("Inputs", ShopTab::Setup),
    ("Output", ShopTab::Setup),
    ("Workers", ShopTab::Workers),
    ("Skill", ShopTab::Setup),
];

fn head_tab(row: &PanelRow) -> Option<ShopTab> {
    match row.as_slice() {
        [(None, text)] => SHOP_HEADS.iter().find(|h| h.0 == text).map(|h| h.1),
        _ => None,
    }
}

/// A status line's tone: working lit, waiting warned, idle dim.
fn status_tone(text: &str) -> Tone {
    match text.split(':').next().unwrap_or("") {
        "Working" | "Writing" => Tone::Good,
        "Idle" => Tone::Dim,
        t if t.starts_with("Waiting") => Tone::Warn,
        _ => Tone::Normal,
    }
}

/// A row as the page draws it: words alone are a note, the rest cells.
fn block_of(row: PanelRow) -> Block {
    match row.as_slice() {
        [(None, text)] => Block::Note(text.clone(), Tone::Normal),
        [(Some(a @ Action::PickLink(..)), label)] => Block::Line(vec![widgets::link(label, *a)]),
        [(None, label), (Some(down), minus), (Some(up), plus)] if minus == "-" && plus == "+" => {
            widgets::stepper(label, *down, *up)
        }
        [(Some(Action::Back), label)] => Block::Line(vec![widgets::button(label, Action::Back)]),
        _ => Block::Line(row.into_iter().map(|(a, l)| Cell::new(a, l)).collect()),
    }
}

/// Shows a block's first words as a problem.
fn warn(block: &mut Block) {
    match block {
        Block::Note(_, tone) => *tone = Tone::Warn,
        Block::Line(cells) => {
            if let Some(cell) = cells.first_mut() {
                cell.tone = Tone::Warn;
            }
        }
        _ => {}
    }
}

/// The workshop's title and the blocks of its open tab: status above the
/// tabs, the notes about magma and power with the setup.
fn workshop_blocks(world: &World, view: &View, at: Pos) -> (String, Vec<Block>) {
    let (rows, short) = marked_rows(world, view, at);
    let mut rows = rows.into_iter().enumerate();
    let mut first = || {
        rows.next()
            .and_then(|(_, r)| r.into_iter().next())
            .map(|c| c.1)
    };
    let title = first().unwrap_or_default();
    let status = first().unwrap_or_default();
    let mut blocks = vec![Block::Line(vec![widgets::chip(
        &status,
        status_tone(&status),
    )])];
    let tabs: Vec<(&str, Action, bool)> = ShopTab::ALL
        .iter()
        .map(|&t| (t.name(), Action::ShopTab(t), t == view.shop_tab))
        .collect();
    blocks.push(inspector::tabs(&tabs));
    let mut tab = ShopTab::Setup;
    for (i, row) in rows {
        if let Some(t) = head_tab(&row) {
            tab = t;
            if t == view.shop_tab && row[0].1 != "Workers" {
                blocks.push(Block::Section(row[0].1.clone()));
            }
        } else if tab == view.shop_tab {
            let mut block = block_of(row);
            if short.contains(&i) {
                warn(&mut block);
            }
            blocks.push(block);
        }
    }
    blocks.push(Block::Line(vec![widgets::button("Back", Action::Back)]));
    (title, blocks)
}

/// What the inspector draws for a site: the same words and actions as
/// `site_page_rows`, a workshop split into tabs.
pub(crate) fn drawn_page(world: &World, view: &View, page: hud::SitePage) -> Page {
    let (title, blocks) = match page {
        hud::SitePage::Workshop(at) => workshop_blocks(world, view, at),
        _ => {
            let mut rows = site_page_rows(world, view, page).into_iter();
            let title = rows
                .next()
                .and_then(|r| r.into_iter().next())
                .map_or_else(String::new, |c| c.1);
            let blocks = match page {
                hud::SitePage::Library(_) => library_blocks(rows),
                _ => rows.map(block_of).collect(),
            };
            (title, blocks)
        }
    };
    if title.is_empty() {
        return Page::default();
    }
    Page {
        blocks: inspector::fitted(widgets::frame(&title, blocks)),
    }
}

/// The rows with a Back row after them, unless there are none.
fn with_back(mut rows: Vec<PanelRow>) -> Vec<PanelRow> {
    if !rows.is_empty() {
        rows.push(one((Some(Action::Back), "Back".to_string())));
    }
    rows
}

pub(crate) fn name_of(world: &World, id: CitizenId) -> String {
    world
        .citizens()
        .get(id)
        .map_or_else(String::new, |c| hud::citizen_name(world, c))
}

/// A heading, then one clickable row per citizen; nothing when empty.
fn section(
    lines: &mut Vec<PanelLine>,
    title: &str,
    ids: &[CitizenId],
    row: impl Fn(CitizenId) -> PanelLine,
) {
    if ids.is_empty() {
        return;
    }
    lines.push((None, title.to_string()));
    lines.extend(ids.iter().map(|&id| row(id)));
}

fn lever_page(world: &World, view: &View, at: Pos) -> Vec<PanelLine> {
    let Some(mech) = world.mechanisms().get(&at) else {
        return Vec::new();
    };
    let Some((_, links)) = mech.source() else {
        return Vec::new();
    };
    let title = piece_name(Piece::Mechanism(mech.kind()));
    let mut lines = vec![(None, capital(title))];
    match mech {
        Mech::Lever(lever) => {
            lines.push((
                None,
                match (lever.queued, lever.thrown) {
                    (true, _) => "Waiting to be pulled",
                    (false, true) => "Thrown",
                    (false, false) => "Not thrown",
                }
                .to_string(),
            ));
            lines.push((
                Some(Action::Lever(at, LeverEdit::Pull)),
                "Pull lever".to_string(),
            ));
        }
        Mech::Plate(plate) => {
            let state = if plate.down { "Pressed" } else { "Not pressed" };
            lines.push((None, state.to_string()));
        }
        Mech::Sensor(sensor) => {
            let state = if sensor.on { "On" } else { "Off" };
            lines.push((None, format!("{state}: {}", world.sensor_reason(at))));
            if let Some(w) = sensor.watch {
                lines.push((None, format!("Watching ({}, {}, {})", w.x, w.y, w.z)));
            }
            if sensor.kind == MechKind::WaterSensor {
                lines.push((None, format!("Trips at water depth {}", sensor.level)));
                let edit = |up: bool, label: &str| {
                    (
                        Some(Action::Lever(at, LeverEdit::Level(up))),
                        label.to_string(),
                    )
                };
                lines.push(edit(false, "Lower level"));
                lines.push(edit(true, "Raise level"));
            }
        }
        _ => {}
    }
    let click = if matches!(mech, Mech::Sensor(_)) {
        "click a bridge, trap or piston, or a tile to watch"
    } else {
        "click a bridge, trap or piston"
    };
    let arm = if view.lever_link {
        format!("Link to...: {click}")
    } else {
        "Link to...".to_string()
    };
    lines.push((Some(Action::Lever(at, LeverEdit::Arm)), arm));
    if links.iter().any(|&t| world.piston_blocked(t)) {
        lines.insert(2, (None, "Citizen in the way".to_string()));
    }
    for &target in links {
        let name = match world.mechanisms().get(&target).map(Mech::kind) {
            Some(MechKind::Bridge) => "bridge",
            Some(MechKind::Piston) => "piston wall",
            Some(MechKind::Floodgate) => "floodgate",
            Some(MechKind::Grate) => "grate",
            Some(MechKind::Door) => "door",
            Some(MechKind::Hatch) => "hatch",
            _ => "spike trap",
        };
        lines.push((
            Some(Action::Lever(at, LeverEdit::Unlink(target))),
            format!(
                "Unlink {name} at ({}, {}, {})",
                target.x, target.y, target.z
            ),
        ));
    }
    lines
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// What drives a bridge, trap or piston, one line per source, and why it
/// is off.
fn source_lines(world: &World, at: Pos, on: bool) -> Vec<PanelLine> {
    let mut lines = Vec::new();
    if !on {
        lines.push((None, format!("Off: {}", world.why_off(at))));
    }
    for (source, lit) in world.sources_of(at) {
        let name = world
            .mechanisms()
            .get(&source)
            .map_or("source", |m| piece_name(Piece::Mechanism(m.kind())));
        lines.push((
            None,
            format!(
                "From {name} at ({}, {}, {}): {}",
                source.x,
                source.y,
                source.z,
                if lit { "on" } else { "off" }
            ),
        ));
    }
    lines
}

fn sink_page(world: &World, at: Pos) -> Vec<PanelLine> {
    match world.mechanisms().get(&at) {
        Some(Mech::Bridge(b)) => {
            let mut lines = vec![
                (None, "Bridge".to_string()),
                (
                    None,
                    if b.raised { "Raised" } else { "Lowered" }.to_string(),
                ),
            ];
            lines.extend(source_lines(world, at, b.want_raised));
            lines
        }
        Some(Mech::Trap(t)) => {
            let mut lines = vec![
                (None, capital(t.kind.trap_name())),
                (None, world.trap_status(at).to_string()),
            ];
            lines.extend(load_lines(at, t));
            lines.push((
                Some(Action::TrapReset(at)),
                format!("Reset: {}", if t.by_hand { "by hand" } else { "automatic" }),
            ));
            let linked = world.linked(at);
            if linked {
                lines.push((None, "Fires when a linked source turns on".to_string()));
                lines.extend(source_lines(world, at, true));
            } else {
                lines.push((None, "Fires when a raider steps on it".to_string()));
            }
            lines
        }
        _ => Vec::new(),
    }
}

/// What a trap holds, and the buttons that let a cage's catch out.
fn load_lines(at: Pos, t: &sim::Trap) -> Vec<PanelLine> {
    match (t.held, t.arm) {
        (Some(sim::Held::Raider(_)), _) => vec![
            (None, "Holds a raider".to_string()),
            (Some(Action::OpenCage(at, false)), "Release".to_string()),
        ],
        (Some(sim::Held::Beast(sp)), _) => vec![
            (None, format!("Holds a {}", sp.name())),
            (Some(Action::OpenCage(at, true)), "Tame".to_string()),
            (Some(Action::OpenCage(at, false)), "Release".to_string()),
        ],
        (None, Some(a)) => vec![(
            None,
            format!("Weapon: {} ({} uses left)", a.kind.name(), a.uses),
        )],
        _ => Vec::new(),
    }
}

fn engine_page(world: &World, view: &View, at: Pos) -> Vec<PanelLine> {
    let Some(e) = world.engines().get(&at) else {
        return Vec::new();
    };
    let edit = |edit: EngineEdit, label: String| (Some(Action::Engine(at, edit)), label);
    let mut lines = vec![(None, e.kind.name().to_string())];
    let notes = world.crew_notes(at);
    if notes.is_empty() || e.hold_fire {
        lines.push((None, world.engine_status(at).to_string()));
    }
    lines.extend(notes.into_iter().map(|n| (None, n)));
    if e.kind == sim::EngineKind::Ballista {
        let side = ["east", "west", "south", "north"][usize::from(e.facing % 4)];
        lines.push((None, format!("Bolts: {} of {}", e.ammo, sim::BALLISTA_AMMO)));
        lines.push(edit(EngineEdit::Turn, format!("Facing: {side}")));
    }
    lines.push(edit(
        EngineEdit::Hold,
        format!("Hold fire: {}", if e.hold_fire { "on" } else { "off" }),
    ));
    lines.extend(crew_lines(world, view, at, e.kind));
    lines
}

fn person(world: &World, id: CitizenId) -> Option<String> {
    world
        .citizens()
        .get(id)
        .map(|c| hud::citizen_name(world, c))
}

/// Who is assigned to a machine, the buttons that change it, and the list
/// of citizens for the seat being filled.
fn crew_lines(world: &World, view: &View, at: Pos, kind: sim::EngineKind) -> Vec<PanelLine> {
    let edit = |edit: EngineEdit, label: String| (Some(Action::Engine(at, edit)), label);
    let group = world.posting(at);
    let seats: &[Option<CitizenId>] = group.map_or(&[], |g| &g.seats);
    let guards = group.is_some_and(|g| g.guards);
    let posts = sim::engine_posts(kind);
    let titles: &[&str] = match kind {
        sim::EngineKind::Ballista => &["Shooter", "Loader"],
        sim::EngineKind::Catapult => &["Operator"],
    };
    let mut lines = Vec::new();
    if guards {
        let doing: &[&str] = match kind {
            sim::EngineKind::Ballista => &["shooting", "loading"],
            sim::EngineKind::Catapult => &["operating"],
        };
        for (seat, who) in seats.iter().enumerate() {
            let Some((id, name)) = who.and_then(|id| Some((id, person(world, id)?))) else {
                continue;
            };
            let post = (0..posts).find(|&p| world.engine_hand(at, p == 1) == Some(id));
            let here = world
                .citizens()
                .get(id)
                .is_some_and(|c| c.crew.is_some_and(|k| k.engine == at));
            let now = match post {
                Some(p) => doing[p],
                None if here => "taking over",
                None => "off duty",
            };
            lines.push(edit(EngineEdit::Pick(seat as u8), format!("{name}: {now}")));
        }
        let free = seats
            .iter()
            .position(Option::is_none)
            .unwrap_or(seats.len());
        lines.push(edit(EngineEdit::Pick(free as u8), "Add guard".to_string()));
    } else {
        for (seat, title) in titles.iter().enumerate() {
            let name = seats
                .get(seat)
                .copied()
                .flatten()
                .and_then(|id| person(world, id))
                .unwrap_or_else(|| "nobody".to_string());
            lines.push(edit(
                EngineEdit::Pick(seat as u8),
                format!("{title}: {name}"),
            ));
        }
    }
    lines.push(edit(
        EngineEdit::Guards(!guards),
        format!("Guards: {}", if guards { "on" } else { "off" }),
    ));
    if let Some(g) = group.filter(|g| g.people().next().is_some()) {
        let label = if g.released { "Man it" } else { "Release" };
        lines.push(edit(EngineEdit::Release(!g.released), label.to_string()));
    }
    let Some((_, seat)) = view.engine_pick.filter(|&(p, _)| p == at) else {
        return lines;
    };
    let index = usize::from(seat);
    let title = if guards {
        "Guard"
    } else {
        titles.get(index).copied().unwrap_or("Guard")
    };
    lines.push((None, format!("{title}:")));
    let held = seats.get(index).copied().flatten();
    if held.is_some() {
        lines.push(edit(EngineEdit::Seat(seat, None), "Nobody".to_string()));
    }
    let mut all: Vec<_> = world
        .citizens()
        .iter()
        .filter(|&(id, _)| world.can_man(id) && !(guards && group.is_some_and(|g| g.has(id))))
        .filter(|&(id, _)| held != Some(id))
        .collect();
    all.sort_by_key(|(_, c)| (std::cmp::Reverse(c.skills.fighting()), c.arrived));
    for (id, c) in all {
        let taken = if world.posted_at(id).is_some() {
            " (assigned)"
        } else {
            ""
        };
        lines.push(edit(
            EngineEdit::Seat(seat, Some(id)),
            format!(
                "{} - fighting {}{taken}",
                hud::citizen_name(world, c),
                c.skills.fighting()
            ),
        ));
    }
    lines
}

fn warehouse_page(world: &World, view: &View, id: sim::ZoneId) -> Vec<PanelLine> {
    let Some(zone) = world.zones().get(id) else {
        return Vec::new();
    };
    let edit = |edit: WarehouseEdit, label: String| (Some(Action::Warehouse(id, edit)), label);
    let filter = zone.filter.map_or("any goods".to_string(), |m| {
        render::material_name(m).to_string()
    });
    let tiles =
        store_in(world, view, id).map_or_else(Default::default, |p| world.stockpile_patch(p));
    let (held, whole) = world.store_fill(&tiles);
    vec![
        (None, "Warehouse".to_string()),
        (None, format!("Holds {held} of {whole}")),
        value_line(world, zone),
        edit(WarehouseEdit::Filter, format!("Takes: {filter}")),
        edit(
            WarehouseEdit::Priority,
            format!("Priority: {}", zone.priority),
        ),
    ]
}

fn store_page(world: &World, at: Pos) -> Vec<PanelRow> {
    let (held, whole) = world.store_fill(&world.stockpile_patch(at));
    let mut rows = vec![
        one((None, "Stockpile".to_string())),
        one((None, format!("Holds {held} of {whole}"))),
    ];
    rows.extend(bin_rows(world, at));
    rows
}

/// How many boxes and barrels the store at `at` is to have.
fn bin_rows(world: &World, at: Pos) -> Vec<PanelRow> {
    let patch = world.stockpile_patch(at);
    let row = |bin| {
        let name = match bin {
            sim::StoreBin::Box => "Boxes",
            sim::StoreBin::Barrel => "Barrels",
        };
        let wanted = world.store_wants(at, bin);
        let there = patch
            .iter()
            .filter(|&&p| world.store_bin(p) == Some(bin))
            .count();
        let label = match usize::from(wanted) {
            0 => format!("{name}: none"),
            n if there < n => format!("{name}: {n}, {there} there"),
            n => format!("{name}: {n}"),
        };
        vec![
            (None, label),
            (Some(Action::Store(at, bin, false)), "-".to_string()),
            (Some(Action::Store(at, bin, true)), "+".to_string()),
        ]
    };
    sim::StoreBin::ALL.into_iter().map(row).collect()
}

fn farm_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(plot) = world.farms().get(&at) else {
        return Vec::new();
    };
    let edit = |edit: FarmEdit, label: String| (Some(Action::Farm(at, edit)), label);
    let kind = world.plot_crop(at);
    let name = kind.map_or("nothing", crop_name);
    let state = match plot.crop {
        Some(c) if c.ripe() => format!("Ripe {}", crop_name(c.kind)),
        Some(c) => format!(
            "Growing {} ({}%)",
            crop_name(c.kind),
            u32::from(c.growth) * 100 / u32::from(c.kind.ripe_at())
        ),
        None => "Empty".to_string(),
    };
    let mut lines = vec![(None, "Farm plot".to_string()), (None, state)];
    if plot.crop.is_none()
        && let Some(k) = kind
    {
        if !k.plants_in(world.season()) {
            lines.push((None, format!("Waiting: {name} is not planted this season")));
        } else if world.stock(k.seed()) == 0 {
            lines.push((
                None,
                format!("Waiting: no {}", render::material_name(k.seed())),
            ));
        }
    }
    let picked = plot.pick.filter(|&k| kind == Some(k));
    lines.push((None, "Plants:".to_string()));
    let mut choices = vec![(None, format!("auto ({name})"))];
    choices.extend(
        world
            .crops_for(at)
            .into_iter()
            .map(|k| (Some(k), crop_name(k).to_string())),
    );
    for (choice, label) in choices {
        let mark = if choice == picked { "> " } else { "" };
        lines.push(edit(FarmEdit::Crop(choice), format!("{mark}{label}")));
    }
    let field = world.farm_field(at).len();
    if field > 1 {
        lines.push(edit(
            FarmEdit::Field,
            format!("Same for the whole field ({field} plots)"),
        ));
    }
    lines
}

fn cart_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(info) = world.cart_info(at) else {
        return Vec::new();
    };
    let name = match world.furniture().get(&at) {
        Some(Furniture::TrackStop) => "Track stop",
        Some(Furniture::MotorTrack) => "Motor track",
        Some(Furniture::Lift) => "Lift",
        _ => "Track",
    };
    let mut lines = vec![(None, name.to_string())];
    if world.carts().contains_key(&at) {
        lines.push((
            None,
            match info.load {
                Some((m, n)) => format!("Cart: {n} {}", render::goods_name(world, m)),
                None => "Cart: empty".to_string(),
            },
        ));
    }
    if !info.why.is_empty() {
        lines.push((None, format!("Waiting: {}", info.why)));
    }
    lines
}

fn belt_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(belt) = world.belt_info(at) else {
        return cart_page(world, at);
    };
    let name = match world.furniture().get(&at) {
        Some(Furniture::Belt(d)) => "Belt, east".to_string().replace(
            "east",
            ["east", "west", "south", "north"][usize::from(d % 4)],
        ),
        _ => "Chute".to_string(),
    };
    let mut lines = vec![(None, name)];
    match belt.load {
        Some((m, n)) => lines.push((
            None,
            format!("Carries: {n} {}", render::goods_name(world, m)),
        )),
        None => lines.push((None, "Carries nothing".to_string())),
    }
    if !belt.stalled.is_empty() {
        lines.push((None, format!("Stalled: {}", belt.stalled)));
    }
    lines
}

fn power_page(world: &World, at: Pos) -> Vec<PanelLine> {
    if let Some(stored) = world.cistern_stored(at) {
        return vec![
            (None, "Cistern".to_string()),
            (
                None,
                format!("Water: {stored} of {}", sim::CISTERN_CAPACITY),
            ),
        ];
    }
    let Some(info) = world.power_info(at) else {
        return belt_page(world, at);
    };
    let name = match world.furniture().get(&at) {
        Some(Furniture::Axle) => "Axle",
        Some(Furniture::Gear) => "Gear",
        Some(Furniture::WaterWheel) => "Water wheel",
        Some(Furniture::Windmill) => "Windmill",
        Some(Furniture::Treadmill) => "Treadmill",
        Some(Furniture::Pump) => "Pump",
        Some(Furniture::ScrewPump) => "Screw pump",
        Some(Furniture::Bellows) => "Bellows",
        Some(Furniture::Belt(_)) => "",
        Some(Furniture::Lift) => "Lift",
        Some(Furniture::MotorTrack) => "Motor track",
        _ => "Motor",
    };
    let mut lines = if name.is_empty() {
        belt_page(world, at)
    } else {
        vec![(None, name.to_string())]
    };
    if matches!(
        world.furniture().get(&at),
        Some(Furniture::Lift | Furniture::MotorTrack)
    ) {
        lines.extend(cart_page(world, at).into_iter().skip(1));
    }
    if let Some(pump) = world.pump_info(at) {
        lines.push((None, pump.why.to_string()));
        lines.push((None, format!("Lifts: {} units a pass", pump.rate)));
        if pump.cranked {
            lines.push((None, "Turned by hand".to_string()));
        }
        lines.push((None, format!("Power: {}", info.why)));
    } else {
        lines.push((None, info.why.to_string()));
    }
    if info.own > 0 {
        lines.push((None, format!("This machine: {} units", info.own)));
    }
    lines.push((None, format!("Network supply: {} units", info.supply)));
    lines.push((None, format!("Network demand: {} units", info.demand)));
    lines.push((None, format!("Lost in axles: {} units", info.lost)));
    lines.push((None, format!("Speed: {}%", info.percent)));
    lines
}

fn piston_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(Mech::Piston(p)) = world.mechanisms().get(&at) else {
        return Vec::new();
    };
    let side = ["east", "west", "south", "north"][usize::from(p.facing % 4)];
    let state = if p.extended { "Extended" } else { "Drawn back" };
    let edit = |edit: PistonEdit, label: String| (Some(Action::Piston(at, edit)), label);
    vec![
        (None, "Piston wall".to_string()),
        (None, state.to_string()),
        (None, format!("Reach: {}", p.reach)),
        edit(PistonEdit::LessReach, "Less reach".to_string()),
        edit(PistonEdit::MoreReach, "More reach".to_string()),
        edit(PistonEdit::Facing, format!("Facing: {side}")),
        edit(
            PistonEdit::Safety,
            format!("Safety: {}", if p.safety { "on" } else { "off" }),
        ),
    ]
    .into_iter()
    .chain(source_lines(world, at, p.want_extended))
    .collect()
}

fn gate_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(mech) = world.mechanisms().get(&at) else {
        return Vec::new();
    };
    let Some(gate) = mech.gate() else {
        let state = if world.pipe_wet(at) { "Full" } else { "Dry" };
        return vec![(None, "Pipe".to_string()), (None, state.to_string())];
    };
    if mech.kind() == MechKind::Grate {
        return vec![
            (None, "Grate".to_string()),
            (None, "Water passes".to_string()),
        ];
    }
    let (name, state, verb) = match (mech.kind(), gate.shut) {
        (MechKind::Floodgate, true) => ("Floodgate", "Shut", "Open floodgate"),
        (MechKind::Floodgate, false) => ("Floodgate", "Open", "Shut floodgate"),
        (MechKind::Door, true) => ("Door", "Locked", "Unlock door"),
        (MechKind::Door, false) => ("Door", "Unlocked", "Lock door"),
        (_, true) => ("Hatch", "Locked", "Unlock hatch"),
        (_, false) => ("Hatch", "Unlocked", "Lock hatch"),
    };
    vec![
        (None, name.to_string()),
        (None, state.to_string()),
        (Some(Action::Gate(at)), verb.to_string()),
    ]
}

/// A heading row of a page.
fn heading(text: &str) -> PanelRow {
    vec![(None, text.to_string())]
}

/// A row of one cell.
fn one(line: PanelLine) -> PanelRow {
    vec![line]
}

/// The rows of a workshop page: what the bench is doing, then its recipe,
/// orders, inputs, output, workers and skill range, each under a heading.
pub(crate) fn workshop_rows(world: &World, view: &View, at: Pos) -> Vec<PanelRow> {
    marked_rows(world, view, at).0
}

/// The workshop's rows, and which of them lack what they need.
fn marked_rows(world: &World, view: &View, at: Pos) -> (Vec<PanelRow>, Vec<usize>) {
    let Some(shop) = world.workshops().get(&at) else {
        return (Vec::new(), Vec::new());
    };
    let stock = world.bench_stock(at);
    let mut short = Vec::new();
    let edit = |edit: ShopEdit, label: &str| (Some(Action::Shop(at, edit)), label.to_string());
    let link = |link: Link, name: &str| {
        let label = if view.linking == Some(link) {
            format!("{name}: click a stockpile")
        } else {
            format!("{name}: {}", linked_text(shop.links(link).len()))
        };
        (Some(Action::PickLink(at, link)), label)
    };
    let mut rows = vec![
        heading(&title_of(shop.kind)),
        heading(&status_text(world, at)),
    ];
    if world.magma_forge(at) {
        let better = shop.kind.lift(shop.stuff()) > 0;
        rows.push(heading(if better {
            "Magma: twice as fast, better work"
        } else {
            "Magma: twice as fast"
        }));
    }
    if let Some(info) = world.power_info(at).filter(|_| shop.kind.powered()) {
        rows.push(heading(&format!("Power: {}, {}%", info.why, info.percent)));
    }
    rows.push(heading("Making"));
    if shop.kind == WorkshopKind::Brewery {
        if stock.no_barrel {
            short.push(rows.len());
        }
        rows.push(heading(&format!("Empty barrels: {}", stock.barrels)));
    }
    for (row, lacks) in recipe_rows(shop, at, &stock, view) {
        if lacks {
            short.push(rows.len());
        }
        rows.push(row);
    }
    if shop.kind == WorkshopKind::Scriptorium {
        rows.extend(writing_rows(world, view, at));
    }
    rows.push(heading("Build queue"));
    rows.extend(queue_rows(world, shop, at));
    rows.push(heading("Keep"));
    rows.extend(keep_rows(world, shop, at));
    rows.push(heading("Inputs"));
    rows.extend(ingredient_rows(shop, at, &stock));
    let burrow = if shop.burrow_input { "on" } else { "off" };
    rows.push(one(edit(
        ShopEdit::BurrowInput,
        &format!("Burrow only: {burrow}"),
    )));
    rows.push(one(link(Link::TakeFrom, "Input from")));
    rows.push(heading("Output"));
    rows.push(one(link(Link::GiveTo, "Product to")));
    rows.extend(worker_rows(world, view, at));
    rows.push(heading("Skill"));
    rows.push(skill_row(shop, at));
    (rows, short)
}

/// The queue lines in order, each with its progress, why it waits when it
/// does, and cells to change its count, move it or take it off.
fn queue_rows(world: &World, shop: &sim::Workshop, at: Pos) -> Vec<PanelRow> {
    if shop.queue.is_empty() {
        return vec![one((None, "Nothing queued".to_string()))];
    }
    let edit = |edit: ShopEdit, label: &str| (Some(Action::Shop(at, edit)), label.to_string());
    let recipes = shop.kind.recipes();
    shop.queue
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let recipe = recipes[usize::from(line.recipe)];
            let kind = kind_words(world.queue_kind(at, i));
            let wait = world
                .line_wait(at, line.recipe)
                .map_or(String::new(), |w| format!(" ({})", wait_text(w)));
            vec![
                (
                    None,
                    format!(
                        "{}. {}{kind} {}/{}{wait}",
                        i + 1,
                        product_text(recipe),
                        line.made,
                        line.count
                    ),
                ),
                edit(ShopEdit::QueueFewer(i), "-"),
                edit(ShopEdit::QueueMore(i), "+"),
                edit(ShopEdit::QueueUp(i), "^"),
                edit(ShopEdit::QueueDown(i), "v"),
                edit(ShopEdit::QueueRemove(i), "x"),
            ]
        })
        .collect()
}

/// The material a line names, as it reads after the product.
fn kind_words(kind: Option<sim::MaterialId>) -> String {
    kind.map_or_else(String::new, |m| format!(", {}", render::material_name(m)))
}

/// The kinds the next orders name, by bench and recipe, and the recipe
/// whose list of kinds is open.
#[derive(Default)]
pub(crate) struct OrderKinds {
    chosen: std::collections::BTreeMap<(Pos, u8), sim::MaterialId>,
    open: Option<(Pos, u8)>,
}

impl OrderKinds {
    pub(crate) fn take(&mut self, at: Pos, edit: ShopEdit) {
        match edit {
            ShopEdit::KindList(base) => {
                self.open = (self.open != Some((at, base))).then_some((at, base));
            }
            ShopEdit::Kind(base, kind) => {
                match kind {
                    Some(m) => self.chosen.insert((at, base), m),
                    None => self.chosen.remove(&(at, base)),
                };
                self.open = None;
            }
            _ => {}
        }
    }
}

/// Any and each kind there is for `recipe`, with its stock, two to a row.
/// The one chosen stays listed when none is left.
fn kind_rows(
    shop: &sim::Workshop,
    at: Pos,
    base: u8,
    input: sim::MaterialId,
    stock: &BenchStock,
    chosen: Option<sim::MaterialId>,
) -> Vec<PanelRow> {
    let mut kinds: std::collections::BTreeMap<sim::MaterialId, u32> = stock
        .kinds(input)
        .filter(|&(m, _)| !shop.refused.contains(&m))
        .collect();
    if let Some(m) = chosen {
        kinds.entry(m).or_default();
    }
    let cell = |kind: Option<sim::MaterialId>, words: String| {
        let mark = if kind == chosen { " (chosen)" } else { "" };
        (
            Some(Action::Shop(at, ShopEdit::Kind(base, kind))),
            format!("{words}{mark}"),
        )
    };
    let mut cells = vec![cell(None, "Any".to_string())];
    cells.extend(
        kinds
            .into_iter()
            .map(|(m, n)| cell(Some(m), format!("{} {n}", render::material_name(m)))),
    );
    cells.chunks(2).map(<[PanelLine]>::to_vec).collect()
}

/// The keep lines, each with how many are in stock against its target.
fn keep_rows(world: &World, shop: &sim::Workshop, at: Pos) -> Vec<PanelRow> {
    if shop.keeps.is_empty() {
        return vec![one((None, "Keep: none".to_string()))];
    }
    let edit = |edit: ShopEdit, label: &str| (Some(Action::Shop(at, edit)), label.to_string());
    let recipes = shop.kind.recipes();
    shop.keeps
        .iter()
        .map(|k| {
            let recipe = recipes[usize::from(k.recipe)];
            let now = world.line_have(at, k.recipe);
            let (_, name) = product_text(recipe)
                .split_once(' ')
                .map_or((String::new(), String::new()), |(a, b)| {
                    (a.to_string(), b.to_string())
                });
            let kind = kind_words(world.keep_kind(at, k.recipe));
            vec![
                (None, format!("{name}{kind}: have {now}, keep {}", k.keep)),
                edit(ShopEdit::KeepFewer(k.recipe), "-"),
                edit(ShopEdit::KeepMore(k.recipe), "+"),
            ]
        })
        .collect()
}

/// Every item the bench knows, once each, with cells to queue one or to keep
/// stock, the metal or the kind to make it of, and whether its input is
/// short of one order. The open list of kinds follows its row.
fn recipe_rows(
    shop: &sim::Workshop,
    at: Pos,
    stock: &BenchStock,
    view: &View,
) -> Vec<(PanelRow, bool)> {
    let recipes = shop.kind.recipes();
    let metals = shop.kind.order_metals();
    shop.kind
        .base_recipes()
        .into_iter()
        .flat_map(|base| {
            let metal = view.order_metals.get(&base).copied();
            let i = shop.kind.in_metal(base, metal);
            let recipe = recipes[i];
            let from = if recipe.input == sim::material::WATER {
                "magma and water".to_string()
            } else {
                crate::names::input_text(recipe)
            };
            let mut label = format!("{} <- {from}", product_text(recipe));
            let found = stock.for_recipe(shop, i);
            if let Some((have, _)) = found {
                label += &format!(", have {have}");
                if let Some((second, _)) = recipe.also {
                    label += &format!(" + {}", stock.of(second));
                }
            }
            let kinds = sim::takes_kinds(recipe.input);
            let key = (at, base as u8);
            let named = view
                .order_kinds
                .chosen
                .get(&key)
                .copied()
                .filter(|&m| kinds && sim::material::matches(recipe.input, m));
            let add = named.map_or(ShopEdit::QueueAdd(i as u8), |m| {
                ShopEdit::QueueAddOf(i as u8, m)
            });
            let keep = if kinds {
                ShopEdit::KeepOf(i as u8, named.unwrap_or(0))
            } else {
                ShopEdit::KeepMore(i as u8)
            };
            let mut row = vec![
                (Some(Action::Shop(at, add)), label),
                (Some(Action::Shop(at, keep)), "Keep".to_string()),
            ];
            let mut list = Vec::new();
            if kinds {
                let word = named.map_or_else(
                    || format!("any {}", render::material_name(recipe.input)),
                    |m| render::material_name(m).to_string(),
                );
                let open = ShopEdit::KindList(base as u8);
                row.push((Some(Action::Shop(at, open)), word));
                if view.order_kinds.open == Some(key) {
                    list = kind_rows(shop, at, base as u8, recipe.input, stock, named);
                }
            }
            if !metals.is_empty() && recipes[base].input == sim::material::METAL {
                // A click takes the next metal, then any again.
                let next = match metal {
                    None => metals.first().copied(),
                    Some(m) => metals.iter().skip_while(|&&k| k != m).nth(1).copied(),
                };
                let pick = ShopEdit::Metal(base as u8, next);
                row.push((
                    Some(Action::Shop(at, pick)),
                    metal.map_or("any metal", render::made_of).to_string(),
                ));
            }
            let short = found.is_some_and(|(_, short)| short);
            std::iter::once((row, short)).chain(list.into_iter().map(|r| (r, false)))
        })
        .collect()
}

/// Plainly what the bench is doing, or why it waits.
fn status_text(world: &World, at: Pos) -> String {
    let Some(shop) = world.workshops().get(&at) else {
        return String::new();
    };
    let recipe = shop.recipe();
    let who = |id: CitizenId| name_of(world, id);
    if shop.kind == WorkshopKind::Scriptorium && !shop.writes.is_empty() {
        return match (shop.worker, world.write_blocker(at)) {
            (Some(id), _) => format!("Writing: {}", who(id)),
            (None, Some(why)) => format!("Waiting: {why}"),
            (None, None) => "Waiting for a scribe".to_string(),
        };
    }
    if let Some(id) = shop.worker {
        return format!("Working: {} on {}", who(id), product_text(recipe));
    }
    if shop.kind.powered()
        && world.power_info(at).is_some_and(|p| p.percent == 0)
        && shop.orders > 0
    {
        return "Waiting: no power".to_string();
    }
    match world.workshop_wait(at).unwrap_or(Wait::Crafter) {
        Wait::NoOrders => "Idle: no orders".to_string(),
        Wait::Enough => "Idle: stock is enough".to_string(),
        Wait::Nobody => "Waiting: nobody qualifies".to_string(),
        wait => format!("Waiting: {}", wait_text(wait)),
    }
}

/// Why a line or a bench cannot start, in a few words.
fn wait_text(wait: Wait) -> String {
    match wait {
        Wait::Refused(m) => format!("not taking {}", crate::names::cost_word(m)),
        Wait::NoInput(m) => format!("no {}", render::material_name(m)),
        Wait::NoBarrel => "no empty barrel (a carpenter makes them)".to_string(),
        Wait::NoItem(kind) => format!("no free {} without a gem", crate::names::item_name(kind)),
        Wait::Nobody => "nobody qualifies".to_string(),
        Wait::NoOrders => "no orders".to_string(),
        Wait::Enough => "stock is enough".to_string(),
        Wait::Working => "being worked".to_string(),
        Wait::Crafter => "waiting for a crafter".to_string(),
        Wait::NoMagma => "no magma in reach".to_string(),
    }
}

/// The ingredient on/off cells with what there is of each, two to a row;
/// none when there is one.
fn ingredient_rows(shop: &sim::Workshop, at: Pos, stock: &BenchStock) -> Vec<PanelRow> {
    let mut inputs: Vec<sim::MaterialId> = shop
        .kind
        .recipes()
        .iter()
        .flat_map(|r| {
            if r.mixed() {
                sim::material::BASE_FOODS.to_vec()
            } else {
                r.parts().map(|(m, _)| m).collect()
            }
        })
        .filter(|&m| m != sim::material::WATER)
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    inputs.retain(|m| seen.insert(*m));
    if inputs.len() < 2 {
        return Vec::new();
    }
    let cells: Vec<PanelLine> = inputs
        .into_iter()
        .map(|m| {
            let state = if shop.refused.contains(&m) {
                "off"
            } else {
                "on"
            };
            (
                Some(Action::Shop(at, ShopEdit::Ingredient(m))),
                format!("{} {}: {state}", crate::names::cost_word(m), stock.of(m)),
            )
        })
        .collect();
    cells.chunks(2).map(<[PanelLine]>::to_vec).collect()
}

/// Who may work here, and with "Choose workers" open, every crafter.
fn worker_rows(world: &World, view: &View, at: Pos) -> Vec<PanelRow> {
    let Some(shop) = world.workshops().get(&at) else {
        return Vec::new();
    };
    let who = match shop.allowed.len() {
        0 => "Workers: any crafter".to_string(),
        1 => format!(
            "Workers: {}",
            shop.allowed
                .first()
                .map_or_else(String::new, |&id| name_of(world, id))
        ),
        n => format!("Workers: {n} allowed"),
    };
    let toggle = if view.choose_workers {
        "Done choosing"
    } else {
        "Choose workers"
    };
    let mut rows = vec![
        heading("Workers"),
        vec![
            (None, who),
            (
                Some(Action::Shop(at, ShopEdit::ChooseWorkers)),
                toggle.to_string(),
            ),
        ],
    ];
    if !view.choose_workers {
        return rows;
    }
    let (unassigned, rest) = sections_for(world, shop.kind.labor());
    let row = |id: CitizenId| {
        let level = world
            .citizens()
            .get(id)
            .map_or(0, |c| c.skills.level(shop.kind.labor()));
        let state = if shop.allowed.contains(&id) {
            ", allowed"
        } else {
            ""
        };
        (
            Some(Action::Shop(at, ShopEdit::Allow(id))),
            format!("{}: crafter {level}{state}", name_of(world, id)),
        )
    };
    let mut lines = Vec::new();
    section(&mut lines, "Unassigned", &unassigned, row);
    section(&mut lines, "Assigned", &rest, row);
    rows.extend(lines.into_iter().map(one));
    rows
}

/// The skill range with a pair of buttons for each end.
fn skill_row(shop: &sim::Workshop, at: Pos) -> PanelRow {
    let edit = |edit: ShopEdit, label: &str| (Some(Action::Shop(at, edit)), label.to_string());
    let name = if shop.kind.labor() == Labors::SMITHING {
        "Smithing"
    } else {
        "Crafting"
    };
    vec![
        (
            None,
            format!("{name} skill {} to {}", shop.min_skill, shop.max_skill),
        ),
        (None, "least".to_string()),
        edit(ShopEdit::LeastSkill(false), "-"),
        edit(ShopEdit::LeastSkill(true), "+"),
        (None, "most".to_string()),
        edit(ShopEdit::MostSkill(false), "-"),
        edit(ShopEdit::MostSkill(true), "+"),
    ]
}

/// The write orders of a scriptorium: what is queued, buttons to queue a
/// book or a copy.
fn writing_rows(world: &World, view: &View, at: Pos) -> Vec<PanelRow> {
    let Some(shop) = world.workshops().get(&at) else {
        return Vec::new();
    };
    let medium = view.write_medium;
    let edit = |edit: ShopEdit, label: String| (Some(Action::Shop(at, edit)), label);
    let mut rows = vec![heading("Writing")];
    let mut queued = vec![(None, format!("Books queued: {}", shop.writes.len()))];
    if !shop.writes.is_empty() {
        queued.push(edit(ShopEdit::ClearWrites, "Clear".to_string()));
    }
    rows.push(queued);
    rows.push(one(edit(
        ShopEdit::NextMedium,
        format!("Medium: {}", medium.name()),
    )));
    let kinds = [
        (WriteKind::History, "history"),
        (WriteKind::Lore, "lore"),
        (WriteKind::Belief, "belief"),
        (WriteKind::Map, "map"),
        (WriteKind::Spells, "spells"),
    ];
    for (n, group) in kinds.chunks(3).enumerate() {
        let mut row = vec![(None, if n == 0 { "Write" } else { "" }.to_string())];
        row.extend(
            group
                .iter()
                .map(|&(kind, label)| edit(ShopEdit::Write(kind, medium), label.to_string())),
        );
        rows.push(row);
    }
    let books = &world.people().lore.books;
    let recent = || {
        books
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, b)| !b.destroyed)
            .take(COPY_ROWS)
    };
    for (id, book) in recent() {
        rows.push(one(edit(
            ShopEdit::Write(WriteKind::Copy(id as u32), medium),
            format!("Copy {}", short(&book.title)),
        )));
    }
    let tongues = world.tongues();
    for (id, book) in recent() {
        for &to in tongues.iter().filter(|&&t| t != book.language) {
            rows.push(one(edit(
                ShopEdit::Write(WriteKind::Translate(id as u32, to), medium),
                format!("Translate {} to {}", short(&book.title), to.name()),
            )));
        }
    }
    for order in &shop.writes {
        let what = write_label(world, order.kind);
        rows.push(heading(&format!("Queued: {what}, {}", order.medium.name())));
    }
    rows
}

fn write_label(world: &World, kind: WriteKind) -> String {
    let title = |id: sim::BookId| short(&world.people().lore.books[id as usize].title);
    match kind {
        WriteKind::History => "history".to_string(),
        WriteKind::Lore => "lore".to_string(),
        WriteKind::Belief => "belief".to_string(),
        WriteKind::Map => "map".to_string(),
        WriteKind::Spells => "spells".to_string(),
        WriteKind::Copy(id) => format!("copy of {}", title(id)),
        WriteKind::Translate(id, to) => format!("{} in {}", title(id), to.name()),
        WriteKind::Own(_) => world.open_wish().map_or_else(String::new, |w| short(w.1)),
    }
}

/// A book title cut to fit a row.
fn short(title: &str) -> String {
    ascii(title).chars().take(TITLE_FIT).collect()
}

/// Letters of a book title a row has room for.
const TITLE_FIT: usize = 22;

/// The text with anything outside ASCII shown as `?`, as the font has no more.
fn ascii(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect()
}

/// Books a scriptorium page offers to copy.
const COPY_ROWS: usize = 6;

pub(crate) fn title_of(kind: WorkshopKind) -> String {
    let name = piece_name(Piece::Furniture(Furniture::Workshop(kind)));
    let mut chars = name.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The button that orders a room's waiting furniture, when some waits.
fn make_row(world: &World, zone: sim::ZoneId) -> Option<PanelLine> {
    let room = world.zones().get(zone)?;
    let waiting = world.furniture_waiting(room.area);
    (waiting > 0).then(|| {
        (
            Some(Action::MakeFurniture(zone)),
            format!("Make missing furniture ({waiting} waiting)"),
        )
    })
}

/// A line for each thing the room still needs, from the sim's rules.
fn need_lines(world: &World, zone: sim::ZoneId) -> Vec<PanelLine> {
    world
        .zone_needs(zone)
        .into_iter()
        .map(|n| (None, n.text().to_string()))
        .collect()
}

/// What a room is worth, in a word.
fn value_line(world: &World, room: &sim::Zone) -> PanelLine {
    let worth = sim::Worth::of(world.room_value(room));
    (None, format!("Room value: {}", worth.word()))
}

/// The last buried a pit's page names.
const BURIED_SHOWN: usize = 30;

/// Everyone who lies out on the tile.
fn bodies_page(world: &World, at: Pos) -> Vec<PanelLine> {
    world
        .bodies_at(at)
        .map(|who| (None, capital(&hud::body_words(world, who))))
        .collect()
}

/// Who lies in a coffin or grave, when and of what they died, and who
/// mourns them.
fn grave_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(who) = world.buried_at(at) else {
        return Vec::new();
    };
    let person = world.people().get(who);
    let mut lines = vec![(None, format!("{}{}", hud::RESTING_PLACE, person.name()))];
    let note = |text: String| (None, text);
    let folk = capital(person.folk.name());
    lines.push(note(format!("{folk}, born in year {}", person.born)));
    if let Some((year, _)) = person.gone {
        let age = person.age(year);
        let day = world.died_at(who).map(hud::season_day);
        let day = day.map_or_else(String::new, |d| format!("{d}, "));
        lines.push(note(format!("Died: {day}Year {year}, aged {age}")));
    }
    let cause = match person.cause {
        Some(sim::DeathCause::Colony(death)) => Some(crate::alerts::died_of(death)),
        Some(sim::DeathCause::OldAge) => Some("old age"),
        Some(sim::DeathCause::Illness) => Some("illness"),
        _ => None,
    };
    lines.extend(cause.map(|c| note(format!("Cause: {c}"))));
    let mourners: Vec<_> = world.mourners_of(who).collect();
    if mourners.is_empty() {
        lines.push(note("Mourned by: nobody".to_string()));
        return lines;
    }
    lines.push(note("Mourned by:".to_string()));
    lines.extend(mourners.into_iter().map(|(id, tie)| {
        let sex = (world.citizens().get(id).and_then(|c| c.person))
            .map_or(sim::Sex::Female, |p| world.people().get(p).sex);
        let here = if world.mourning_for(id) == Some(who) && world.mourning_at(id).is_some() {
            ", here now"
        } else {
            ""
        };
        (
            Some(Action::SelectCitizen(id)),
            format!("{}, {}{here}", name_of(world, id), tie.word(sex)),
        )
    }));
    lines
}

/// A room with no page of its own: its kind, size and what it lacks.
fn zone_page(world: &World, zone: sim::ZoneId) -> Vec<PanelLine> {
    let Some(room) = world.zones().get(zone) else {
        return Vec::new();
    };
    let mut lines = vec![(None, capital(hud::room_word(room.kind)))];
    lines.push((None, format!("{} tiles", room.area.positions().count())));
    if !matches!(room.kind, ZoneKind::Pasture | ZoneKind::BurialPit) {
        lines.push(value_line(world, room));
    }
    if room.kind == ZoneKind::BurialPit {
        let held = |p: Pos| world.pits().get(&p).into_iter().flatten();
        let buried: Vec<_> = room.area.positions().flat_map(held).collect();
        let room = room.area.positions().count() * sim::PIT_HOLDS;
        lines.push((None, format!("Buried: {} of {room}", buried.len())));
        let names = buried.iter().rev().take(BURIED_SHOWN);
        lines.extend(names.map(|&&who| {
            let folk = world.people().get(who).folk.name();
            (None, format!("{}, {folk}", hud::dead_words(world, who)))
        }));
        if buried.len() > BURIED_SHOWN {
            lines.push((None, format!("and {} more", buried.len() - BURIED_SHOWN)));
        }
    }
    let beds = world.beds_in(room.area);
    if beds > 0 {
        lines.push((None, format!("Beds: {beds}")));
    }
    lines.extend(need_lines(world, zone));
    lines.extend(make_row(world, zone));
    if room.kind == ZoneKind::Guildhall {
        lines.extend(guild_rows(world, zone, room.guild));
    }
    lines
}

/// A guildhall's guild, then a row for each guild that exists and one for
/// none.
fn guild_rows(world: &World, zone: sim::ZoneId, owner: Option<u8>) -> Vec<PanelLine> {
    let name = |labor: u8| {
        world
            .guilds()
            .iter()
            .find(|g| g.labor == labor)
            .map_or_else(|| "nobody".to_string(), sim::Guild::name)
    };
    let mut lines = vec![(
        None,
        format!("Guild: {}", owner.map_or("none".to_string(), name)),
    )];
    lines.push((None, "Assign to...".to_string()));
    for g in world.guilds() {
        let state = if owner == Some(g.labor) {
            ", has this hall"
        } else {
            ""
        };
        lines.push((
            Some(Action::GiveHall(zone, Some(g.labor))),
            format!("{}{state}", g.name()),
        ));
    }
    lines.push((Some(Action::GiveHall(zone, None)), "None".to_string()));
    lines
}

/// Whose a chest or wardrobe is, and what each of them has in it.
fn chest_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(&piece) = world.furniture().get(&at) else {
        return Vec::new();
    };
    let title = format!(
        "{} {}",
        capital(render::made_of(world.furniture_material(at))),
        crate::names::piece_name(sim::Piece::Furniture(piece))
    );
    let mut lines = vec![(None, title)];
    let owners = world.piece_owners(at);
    if owners.is_empty() {
        lines.push((None, "Owner: nobody".to_string()));
    }
    for id in owners {
        lines.push((
            Some(Action::SelectCitizen(id)),
            format!("Owner: {}", name_of(world, id)),
        ));
        let holds = match (piece, world.things_of(id)) {
            (sim::Furniture::Wardrobe, _) => {
                let other = match world.set_away(id) {
                    Some(_) if world.in_winter_clothes(id) => "normal set, ",
                    Some(_) => "winter set, ",
                    None => "",
                };
                format!("Clothes: {other}{}", hud::spares_text(world.pack_sets(id)))
            }
            (_, []) => "Empty".to_string(),
            (_, own) => capital(&hud::things_text(world, own)),
        };
        lines.push((None, holds));
    }
    lines
}

fn bedroom_page(world: &World, zone: sim::ZoneId) -> Vec<PanelLine> {
    let Some(room) = world
        .zones()
        .get(zone)
        .filter(|z| matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office))
    else {
        return Vec::new();
    };
    let office = room.kind == ZoneKind::Office;
    let title = if office { "Office" } else { "Bedroom" };
    let mut lines = vec![(None, title.to_string()), value_line(world, room)];
    lines.extend(need_lines(world, zone));
    lines.extend(make_row(world, zone));
    match room.owner {
        Some(owner) => {
            let by_hand = if room.locked { ", given by hand" } else { "" };
            lines.push((None, format!("Owner: {}{by_hand}", name_of(world, owner))));
            lines.push((
                Some(Action::GiveRoom(zone, None)),
                "Free the room".to_string(),
            ));
        }
        None => lines.push((None, "Owner: nobody".to_string())),
    }
    lines.push((None, "Assign to...".to_string()));
    let (unassigned, rest) = sleeper_sections(world);
    let row = |id: CitizenId| {
        let (have, here, other) = if office {
            (world.office_of(id), ", works here", ", has an office")
        } else {
            (world.bedroom_of(id), ", sleeps here", ", has a bedroom")
        };
        let state = match have {
            Some(z) if z == zone => here,
            Some(_) => other,
            None => "",
        };
        (
            Some(Action::GiveRoom(zone, Some(id))),
            format!("{}{state}", name_of(world, id)),
        )
    };
    section(&mut lines, "Unassigned", &unassigned, row);
    section(&mut lines, "Assigned", &rest, row);
    lines
}

/// The books' rows drawn as one table, the words around them as they are.
fn library_blocks(rows: impl Iterator<Item = PanelRow>) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut table = Vec::new();
    for row in rows {
        if matches!(row.as_slice(), [(Some(Action::OpenBook(_)), _), _, _]) {
            table.push(widgets::row(widgets::cells(row)));
            continue;
        }
        if !table.is_empty() {
            blocks.push(widgets::table(&BOOK_COLS, std::mem::take(&mut table)));
        }
        blocks.push(match row.as_slice() {
            [(None, head)] if LIBRARY_HEADS.contains(&head.as_str()) => {
                Block::Section(head.clone())
            }
            [(Some(a @ (Action::ToggleLibraryOrders | Action::ToggleOwnBooks)), label)] => {
                let on = label.ends_with(": on");
                Block::Line(vec![widgets::toggle(label, on, *a)])
            }
            [
                (None, label),
                (Some(a @ Action::SelectCitizen(_)), name),
                posts,
            ] => {
                let posts = Cell::new(posts.0, &posts.1).width(64.0);
                let label = Cell::text(label).width(104.0);
                Block::Line(vec![label, widgets::link(name, *a).width(200.0), posts])
            }
            [(None, label), (Some(a @ Action::SelectCitizen(_)), name)] => {
                let label = Cell::text(label).width(104.0);
                Block::Line(vec![label, widgets::link(name, *a).width(200.0)])
            }
            _ => block_of(row),
        });
    }
    if !table.is_empty() {
        blocks.push(widgets::table(&BOOK_COLS, table));
    }
    blocks
}

const BOOK_COLS: [(&str, f32); 3] = [("Book", 228.0), ("State", 84.0), ("Worth", 48.0)];
const LIBRARY_HEADS: [&str; 2] = ["Learned from books", "Lost books"];

/// Who the librarian is, what waits for them, and whether they may order
/// copies and translations.
fn librarian_rows(world: &World) -> Vec<PanelRow> {
    let holder = world.holder(sim::Post::Librarian);
    let mut who = match holder {
        Some(id) => vec![
            (None, "Librarian:".to_string()),
            (Some(Action::SelectCitizen(id)), name_of(world, id)),
        ],
        None => vec![(None, "Librarian: none".to_string())],
    };
    who.push((
        Some(Action::OpenPost(sim::Post::Librarian)),
        "Posts".to_string(),
    ));
    let mut rows = vec![who];
    let waits = world.library_waits();
    let mut words = Vec::new();
    if waits.loose > 0 {
        words.push(format!("{} loose", waits.loose));
    }
    if waits.wet > 0 {
        words.push(format!("{} in water", waits.wet));
    }
    words.extend(waits.order.map(|kind| write_label(world, kind)));
    if !words.is_empty() {
        rows.push(one((None, format!("Waiting: {}", words.join(", ")))));
    }
    if holder.is_some() {
        let on = if world.library_orders() { "on" } else { "off" };
        rows.push(one((
            Some(Action::ToggleLibraryOrders),
            format!("Copies and translations: {on}"),
        )));
    }
    let on = if world.own_books() { "on" } else { "off" };
    rows.push(one((
        Some(Action::ToggleOwnBooks),
        format!("People write their own books: {on}"),
    )));
    if let Some((who, title)) = world.open_wish() {
        rows.push(vec![
            (None, "Writes:".to_string()),
            (Some(Action::SelectCitizen(who)), name_of(world, who)),
        ]);
        rows.push(one((None, title.to_string())));
    }
    rows
}

/// A library's value and its books with what each adds, the worthiest
/// first. A book's row opens it. Its state is why nobody reads it.
fn library_rows(world: &World, zone: sim::ZoneId) -> Vec<PanelRow> {
    let Some(room) = world
        .zones()
        .get(zone)
        .filter(|z| z.kind == ZoneKind::Library)
    else {
        return Vec::new();
    };
    let mut lines = vec![
        (None, "Library".to_string()),
        (None, format!("Value: {}", world.library_value(zone))),
        value_line(world, room),
    ];
    let mut rows: Vec<PanelRow> = lines.drain(..).map(one).collect();
    rows.extend(librarian_rows(world));
    for (item, worth) in world.library_books(zone) {
        let Some(id) = world.items().get(item).and_then(|i| i.book) else {
            continue;
        };
        let book = &world.people().lore.books[id as usize];
        let state = match world.wetness(id) {
            Some(wet) => wet.word(),
            None if !world.anyone_reads(book.language) => "no reader",
            None => "",
        };
        rows.push(vec![
            (Some(Action::OpenBook(id)), book.title.clone()),
            (None, state.to_string()),
            (None, worth.to_string()),
        ]);
    }
    let learned = world.learned_from_books();
    if !learned.is_empty() {
        let names = legends::names_of_world(world);
        lines.push((None, "Learned from books".to_string()));
        for (who, book) in learned {
            let Some(name) = subject_name(&names, who) else {
                continue;
            };
            let title = &names.people.lore.books[book as usize].title;
            lines.push((Some(Action::OpenSubject(who)), format!("{name} ({title})")));
        }
    }
    let lost = &world.people().lore.lost;
    if !lost.is_empty() {
        lines.push((None, "Lost books".to_string()));
        for &(id, reason) in lost {
            let text = format!("{} ({})", hud::book_text(world, id), reason.name());
            lines.push((Some(Action::OpenBook(id)), text));
        }
    }
    rows.extend(lines.into_iter().map(one));
    rows
}

/// A great monster's page: its name for the title, then the description.
fn beast_page(
    world: &World,
    great: beastlore::Great,
    witness: Option<CitizenId>,
) -> Vec<PanelLine> {
    let names = legends::names_of_world(world);
    let brief = match great {
        beastlore::Great::Lore(id) => beastlore::brief_of_lore(&names, id),
        beastlore::Great::Monster(id) => world
            .monsters()
            .iter()
            .find(|m| m.id == id)
            .and_then(|m| beastlore::brief_of_monster(&names, m)),
    };
    let Some(brief) = brief else {
        return Vec::new();
    };
    let witness = witness
        .and_then(|id| world.citizens().get(id))
        .map(|c| hud::citizen_name(world, c));
    let mut lines = vec![(None, brief.name.clone())];
    lines.extend(
        beastlore::describe(names.history_seed, &brief, witness.as_deref())
            .into_iter()
            .map(|text| (None, text)),
    );
    lines
}

/// A book's title, who wrote it and what it tells, plainly.
fn book_page(world: &World, id: sim::BookId) -> Vec<PanelLine> {
    let Some(book) = world.people().lore.books.get(id as usize) else {
        return Vec::new();
    };
    let names = legends::names_of_world(world);
    let mut lines = vec![
        (None, "Book".to_string()),
        (None, hud::book_text(world, id)),
        (None, format!("Language: {}", book.language.name())),
    ];
    if let Some((item, i)) = world.items().iter().find(|(_, i)| i.book == Some(id)) {
        let quality = crate::names::quality_name(i.quality);
        lines.push((None, format!("Quality: {quality}")));
        lines.push((None, format!("Worth: {}", world.book_worth(item))));
    }
    if world.read_books().contains(&id) {
        lines.push((None, "Read by the colony".to_string()));
    }
    let told = sim::own_words(&names, book);
    lines.extend(told.into_iter().map(|(_, l)| (None, sim::plain(&l))));
    for (at, &what) in book.contents.iter().enumerate() {
        if matches!(what, sim::Knowledge::Own(_)) {
            continue;
        }
        let swaps = book.swaps(at);
        let mut words = entry_words(&names, what, &swaps);
        if !swaps.is_empty() {
            words += " (per the book)";
        }
        lines.push((None, words));
    }
    lines
}

/// The name a subject goes by in the book.
fn subject_name(names: &sim::Names, who: sim::Subject) -> Option<String> {
    match who {
        sim::Subject::Person(p) => Some(names.people.get(p).name()),
        sim::Subject::Place(p) => Some(names.settlements[usize::from(p)].name.clone()),
        sim::Subject::Realm(f) => Some(names.factions[usize::from(f)].name.clone()),
        _ => None,
    }
}

/// What an entry says, with the names the book gives where a copyist
/// slipped.
fn entry_words(
    names: &sim::Names,
    what: sim::Knowledge,
    swaps: &[(sim::Subject, sim::Subject)],
) -> String {
    match what {
        sim::Knowledge::History(i) => {
            names
                .people
                .history
                .entries()
                .get(i as usize)
                .map_or_else(String::new, |e| {
                    e.sentence(names)
                        .into_iter()
                        .map(|seg| {
                            let shown = swaps.iter().find(|(was, _)| Some(*was) == seg.link);
                            shown
                                .and_then(|&(_, now)| subject_name(names, now))
                                .unwrap_or(seg.text)
                        })
                        .collect()
                })
        }
        sim::Knowledge::Own(_) => String::new(),
        sim::Knowledge::Lore(i) => format!(
            "Lore of {}",
            LABORS.get(usize::from(i)).map_or("a craft", |l| l.1)
        ),
        sim::Knowledge::Belief(i) => format!(
            "Belief in {}",
            names
                .people
                .pantheon
                .get(usize::from(i))
                .map_or("a god", |d| d.name.as_str())
        ),
        sim::Knowledge::Map(town) => format!(
            "Map of {}",
            names
                .settlements
                .get(usize::from(town))
                .map_or("a town", |s| s.name.as_str())
        ),
        sim::Knowledge::Arcane(s) => format!(
            "Spell: {}",
            crate::spells::SPELL_NAMES
                .get(usize::from(s))
                .copied()
                .unwrap_or("unknown")
        ),
    }
}

#[cfg(test)]
mod wait_tests {
    use super::*;
    use sim::{Area, Command, Furniture, Map, MaterialId, Rng, material};

    #[test]
    fn each_wait_has_its_own_words() {
        let said = [
            (Wait::Refused(material::SUNROOT), "not taking "),
            (Wait::NoInput(material::SUNROOT), "no "),
            (Wait::NoBarrel, "no empty barrel (a carpenter makes them)"),
            (
                Wait::NoItem(sim::ItemKind::Chair),
                "no free chair without a gem",
            ),
            (Wait::Nobody, "nobody qualifies"),
            (Wait::NoOrders, "no orders"),
            (Wait::Enough, "stock is enough"),
            (Wait::Working, "being worked"),
            (Wait::Crafter, "waiting for a crafter"),
            (Wait::NoMagma, "no magma in reach"),
        ];
        for (wait, start) in said {
            let text = wait_text(wait);
            assert!(text.starts_with(start), "{wait:?}: {text}");
        }
        let m: MaterialId = material::SUNROOT;
        assert_ne!(
            wait_text(Wait::Refused(m)),
            wait_text(Wait::NoInput(m)),
            "refusing is not lacking"
        );
        assert!(wait_text(Wait::Refused(m)).len() > "not taking ".len());
        assert!(wait_text(Wait::NoInput(m)).len() > "no ".len());
    }

    #[test]
    fn the_status_line_names_an_idle_or_stuck_bench() {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, 10),
        });
        let at = Pos::new(5, 5, 10);
        let made = match WorkshopKind::Kitchen.recipes()[0].product {
            sim::Product::Bulk { material, .. } => material,
            _ => unreachable!("the kitchen makes bulk"),
        };
        w.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Kitchen),
        });
        w.apply_pending();
        assert_eq!(status_text(&w, at), "Idle: no orders");
        w.submit(Command::AddGoods {
            at: Pos::new(2, 2, 10),
            material: made,
            amount: 5,
        });
        w.apply_pending();
        w.submit(Command::KeepSet {
            at,
            recipe: 0,
            keep: 1,
        });
        w.apply_pending();
        assert_eq!(status_text(&w, at), "Idle: stock is enough");
        w.submit(Command::SetSkillRange {
            at,
            min: 15,
            max: 20,
        });
        w.submit(Command::KeepSet {
            at,
            recipe: 0,
            keep: 50,
        });
        w.apply_pending();
        assert_eq!(status_text(&w, at), "Waiting: nobody qualifies");
    }
}

#[cfg(test)]
mod value_tests {
    use super::*;
    use sim::{Area, Command, Likeness, Map, Shape, Tile, material};

    #[test]
    fn every_kind_of_room_says_its_value_by_the_one_measure() {
        let view = crate::tests::test_view();
        for kind in [
            ZoneKind::Bedroom,
            ZoneKind::Office,
            ZoneKind::Dormitory,
            ZoneKind::Hospital,
            ZoneKind::Pasture,
            ZoneKind::Temple,
            ZoneKind::Tavern,
            ZoneKind::Jail,
            ZoneKind::Guildhall,
            ZoneKind::Library,
            ZoneKind::Vault,
            ZoneKind::Tomb,
            ZoneKind::Armory,
            ZoneKind::Barracks,
            ZoneKind::ArcheryRange,
            ZoneKind::Warehouse,
            ZoneKind::ThroneRoom,
            ZoneKind::BurialPit,
        ] {
            let mut w = World::new(Map::new(
                1,
                1,
                1,
                Tile::new(material::STONE, Shape::Floor).with_revealed(true),
            ));
            w.submit(Command::SetZone {
                area: Area::new(Pos::new(2, 2, 1), Pos::new(6, 6, 1)),
                zone: Some(kind),
            });
            w.apply_pending();
            let (zone, _) = w.zones().iter().next().expect("a zone");
            let page = match kind {
                ZoneKind::Bedroom | ZoneKind::Office => hud::SitePage::Bedroom(zone),
                ZoneKind::Warehouse => hud::SitePage::Warehouse(zone),
                ZoneKind::Library => hud::SitePage::Library(zone),
                _ => hud::SitePage::Zone(zone),
            };
            let said = |w: &World| -> Vec<String> {
                let lines = site_page_lines(w, &view, page).into_iter();
                lines
                    .map(|(_, l)| l)
                    .filter(|l| l.starts_with("Room value"))
                    .collect()
            };
            if matches!(kind, ZoneKind::Pasture | ZoneKind::BurialPit) {
                assert!(said(&w).is_empty());
                continue;
            }
            assert_eq!(said(&w), ["Room value: plain"], "{kind:?}");
            let shows = Likeness::Beast(sim::BeastKind::Roc);
            for (n, word) in [(2, "fine"), (6, "grand"), (14, "splendid")] {
                for i in 0..n {
                    let at = Pos::new(2 + i % 5, 2 + i / 5, 1);
                    if w.statue_at(at).is_none() {
                        w.put_statue_for_tests(at, material::SYLUVEL, shows, 2);
                    }
                }
                assert_eq!(said(&w), [format!("Room value: {word}")], "{kind:?}");
            }
        }
    }
}

#[cfg(test)]
mod stock_tests {
    use super::*;
    use sim::{Area, Command, Furniture, Map, Rng, material};

    fn bench(kind: WorkshopKind, goods: &[(sim::MaterialId, u16)]) -> (World, Pos) {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        let at = Pos::new(5, 5, 10);
        w.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(kind),
        });
        for (i, &(material, amount)) in goods.iter().enumerate() {
            w.submit(Command::AddGoods {
                at: Pos::new(2 + i as i32, 2, 10),
                material,
                amount,
            });
        }
        w.apply_pending();
        (w, at)
    }

    /// The page's words, a row to a line, `!` before a row shown as a problem.
    fn drawn(w: &World, at: Pos, tab: ShopTab) -> String {
        let mut view = crate::tests::test_view();
        view.shop_tab = tab;
        let page = drawn_page(w, &view, hud::SitePage::Workshop(at));
        let text = |cells: &[Cell]| {
            let bad = cells.first().is_some_and(|c| c.tone == Tone::Warn);
            let words: Vec<&str> = cells.iter().map(|c| c.label.as_str()).collect();
            format!("{}{}", if bad { "!" } else { "" }, words.join(" | "))
        };
        page.blocks
            .iter()
            .map(|b| match b {
                Block::Line(cells) => text(cells),
                Block::Note(t, Tone::Warn) => format!("!{t}"),
                Block::Note(t, _) | Block::Section(t) => t.clone(),
                Block::Header(c) => c.label.clone(),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn has(page: &str, line: &str) -> bool {
        page.lines().any(|l| l == line)
    }

    #[test]
    fn a_brewery_page_says_what_there_is_to_brew() {
        let (mut w, at) = bench(
            WorkshopKind::Brewery,
            &[(material::SUNROOT, 14), (material::BERRIES, 2)],
        );
        let orders = drawn(&w, at, ShopTab::Orders);
        println!("{orders}");
        assert!(has(&orders, "!Empty barrels: 0"), "{orders}");
        assert!(orders.contains("<- 2 sunroot, have 14 | Keep"), "{orders}");
        assert!(!orders.contains("!2 brew <- 2 sunroot"), "{orders}");
        let line = |what: &str| orders.lines().find(|l| l.contains(what)).unwrap();
        assert!(line("berries, have 2").starts_with('!'), "{orders}");
        assert!(line("dimcap, have 0").starts_with('!'), "{orders}");
        assert!(!line("sunroot, have 14").starts_with('!'), "{orders}");
        w.submit(Command::SetIngredient {
            at,
            material: material::SUNROOT,
            allowed: false,
        });
        w.apply_pending();
        let setup = drawn(&w, at, ShopTab::Setup);
        println!("{setup}");
        assert!(setup.contains("sunroot 14: off"), "{setup}");
        assert!(setup.contains("berries 2: on"), "{setup}");
        assert!(setup.contains("dimcap 0: on"), "{setup}");
        let orders = drawn(&w, at, ShopTab::Orders);
        assert!(
            has(&orders, "!3 brew <- 2 sunroot, have 0 | Keep"),
            "{orders}"
        );
    }

    #[test]
    fn a_kitchen_page_counts_all_food_for_meals_and_each_food_for_inputs() {
        let (w, at) = bench(
            WorkshopKind::Kitchen,
            &[(material::SUNROOT, 3), (material::MEAT, 4)],
        );
        let orders = drawn(&w, at, ShopTab::Orders);
        let setup = drawn(&w, at, ShopTab::Setup);
        println!("{orders}\n{setup}");
        assert!(orders.contains("any food, have 7 | Keep"), "{orders}");
        assert!(setup.contains("sunroot 3: on"), "{setup}");
        assert!(setup.contains("meat 4: on"), "{setup}");
        assert!(!orders.contains("barrels"), "{orders}");
    }

    #[test]
    fn a_forge_page_shows_no_count_for_casting() {
        let (w, at) = bench(WorkshopKind::Forge, &[]);
        let orders = drawn(&w, at, ShopTab::Orders);
        println!("{orders}");
        let casts: Vec<&str> = orders
            .lines()
            .filter(|l| l.contains("magma and water"))
            .collect();
        assert!(!casts.is_empty(), "{orders}");
        for line in casts {
            assert!(!line.contains("have") && !line.starts_with('!'), "{line}");
        }
        assert!(orders.contains("metal, have 0 | Keep"), "{orders}");
    }

    #[test]
    fn a_linked_bench_page_counts_the_linked_stockpile_only() {
        let (mut w, at) = bench(WorkshopKind::Carpenter, &[(material::WOOD, 4)]);
        w.submit(Command::AddGoods {
            at: Pos::new(12, 2, 10),
            material: material::WOOD,
            amount: 30,
        });
        let tile = Pos::new(2, 2, 10);
        w.submit(Command::SetStockpile {
            area: Area::single(tile),
            on: true,
        });
        w.apply_pending();
        assert!(drawn(&w, at, ShopTab::Orders).contains("wood, have 34 |"));
        w.submit(Command::LinkStockpile {
            at,
            tile,
            link: sim::Link::TakeFrom,
            on: true,
        });
        w.apply_pending();
        let orders = drawn(&w, at, ShopTab::Orders);
        println!("{orders}\n{}", drawn(&w, at, ShopTab::Setup));
        assert!(orders.contains("wood, have 4 |"), "{orders}");
    }
}
