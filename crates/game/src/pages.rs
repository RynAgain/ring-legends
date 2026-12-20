//! The pages the side panel opens when a workshop or a bedroom is clicked
//! on the map, and the order their citizen lists come in.

use super::*;
use sim::WriteKind;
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

pub(crate) fn site_page_lines(world: &World, view: &View, page: hud::SitePage) -> Vec<PanelLine> {
    let mut lines = match page {
        hud::SitePage::Workshop(at) => workshop_page(world, view, at),
        hud::SitePage::Lever(at) => lever_page(world, view, at),
        hud::SitePage::Piston(at) => piston_page(world, at),
        hud::SitePage::Gate(at) => gate_page(world, at),
        hud::SitePage::Sink(at) => sink_page(world, at),
        hud::SitePage::Engine(at) => engine_page(world, at),
        hud::SitePage::Power(at) => power_page(world, at),
        hud::SitePage::Bedroom(zone) => bedroom_page(world, zone),
        hud::SitePage::Library(zone) => library_page(world, zone),
        hud::SitePage::Warehouse(zone) => warehouse_page(world, zone),
        hud::SitePage::Book(book) => book_page(world, book),
    };
    if !lines.is_empty() {
        lines.push((Some(Action::Back), "Back".to_string()));
    }
    lines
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

fn engine_page(world: &World, at: Pos) -> Vec<PanelLine> {
    let Some(e) = world.engines().get(&at) else {
        return Vec::new();
    };
    let edit = |edit: EngineEdit, label: String| (Some(Action::Engine(at, edit)), label);
    let mut lines = vec![
        (None, e.kind.name().to_string()),
        (None, world.engine_status(at).to_string()),
    ];
    if e.kind == sim::EngineKind::Ballista {
        let side = ["east", "west", "south", "north"][usize::from(e.facing % 4)];
        lines.push(edit(EngineEdit::Turn, format!("Facing: {side}")));
    }
    lines.push(edit(
        EngineEdit::Hold,
        format!("Hold fire: {}", if e.hold_fire { "on" } else { "off" }),
    ));
    lines
}

fn warehouse_page(world: &World, id: sim::ZoneId) -> Vec<PanelLine> {
    let Some(zone) = world.zones().get(id) else {
        return Vec::new();
    };
    let edit = |edit: WarehouseEdit, label: String| (Some(Action::Warehouse(id, edit)), label);
    let filter = zone.filter.map_or("any goods".to_string(), |m| {
        render::material_name(m).to_string()
    });
    let held: u32 = world
        .stockpile_patch(zone.area.min())
        .iter()
        .filter_map(|p| world.piles().get(p))
        .map(|pile| u32::from(pile.amount))
        .sum();
    let tiles = world.stockpile_patch(zone.area.min()).len();
    vec![
        (None, "Warehouse".to_string()),
        (
            None,
            format!(
                "Holds {held} of {}",
                tiles as u32 * u32::from(sim::STOCKPILE_CAPACITY)
            ),
        ),
        edit(WarehouseEdit::Filter, format!("Takes: {filter}")),
        edit(
            WarehouseEdit::Priority,
            format!("Priority: {}", zone.priority),
        ),
    ]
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
                Some((m, n)) => format!("Cart: {n} {}", render::material_name(m)),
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
        Some((m, n)) => lines.push((None, format!("Carries: {n} {}", render::material_name(m)))),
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
    let (name, state, verb) = match (mech.kind(), gate.shut) {
        (MechKind::Floodgate, true) => ("Floodgate", "Shut", "Open floodgate"),
        (MechKind::Floodgate, false) => ("Floodgate", "Open", "Shut floodgate"),
        (MechKind::Grate, true) => ("Grate", "Shut", "Open grate"),
        (MechKind::Grate, false) => ("Grate", "Open", "Shut grate"),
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

fn workshop_page(world: &World, view: &View, at: Pos) -> Vec<PanelLine> {
    let Some(shop) = world.workshops().get(&at) else {
        return Vec::new();
    };
    let recipe = shop.recipe();
    let recipes = shop.kind.recipes().len();
    let product = product_text(recipe);
    let edit = |edit: ShopEdit, label: String| (Some(Action::Shop(at, edit)), label);
    let link = |link: Link, name: &str| {
        let label = if view.linking == Some(link) {
            format!("{name}: click a stockpile")
        } else {
            format!("{name}: {}", linked_text(shop.links(link).len()))
        };
        (Some(Action::PickLink(at, link)), label)
    };
    let mut lines = vec![
        (None, title_of(shop.kind)),
        (None, recipe_text(&product, recipe)),
        (None, format!("Orders: {}", shop.orders)),
        edit(ShopEdit::MoreOrders, "More orders".to_string()),
        edit(ShopEdit::FewerOrders, "Fewer orders".to_string()),
        (
            None,
            match shop.keep {
                0 => "No standing order".to_string(),
                n => format!(
                    "Keep {n} {}",
                    product.split_once(' ').map_or("", |(_, name)| name)
                ),
            },
        ),
        edit(ShopEdit::MoreKept, format!("Keep {KEEP_STEP} more")),
        edit(ShopEdit::FewerKept, format!("Keep {KEEP_STEP} fewer")),
        if recipes > 1 {
            edit(
                ShopEdit::NextRecipe,
                format!("Next recipe ({} of {recipes})", shop.recipe + 1),
            )
        } else {
            (None, "Next recipe: only one recipe".to_string())
        },
        edit(
            ShopEdit::BurrowInput,
            format!(
                "Input from its burrow only: {}",
                if shop.burrow_input { "on" } else { "off" }
            ),
        ),
        link(Link::TakeFrom, "Link input stockpile"),
        link(Link::GiveTo, "Link product stockpile"),
        (
            None,
            match shop.allowed.len() {
                0 => "Workers: any crafter".to_string(),
                n => format!("Workers: {n} allowed"),
            },
        ),
    ];
    if world.magma_forge(at) {
        lines.insert(3, (None, "Fired by magma: twice as fast".to_string()));
    }
    let mut inputs: Vec<sim::MaterialId> = shop
        .kind
        .recipes()
        .iter()
        .map(|r| r.input)
        .filter(|&m| m != sim::material::WATER)
        .collect();
    inputs.dedup();
    if inputs.len() > 1 {
        for m in inputs {
            let state = if shop.refused.contains(&m) {
                "no"
            } else {
                "yes"
            };
            lines.push(edit(
                ShopEdit::Ingredient(m),
                format!("Takes {}: {state}", render::material_name(m)),
            ));
        }
    }
    if shop.kind == WorkshopKind::Scriptorium {
        lines.extend(writing_lines(world, view, at));
    }
    if let Some(info) = world.power_info(at).filter(|_| shop.kind.powered()) {
        lines.insert(1, (None, info.why.to_string()));
        lines.insert(2, (None, format!("Speed: {}%", info.percent)));
    }
    lines.push((
        None,
        format!(
            "{} skill: {} to {}",
            if shop.kind.labor() == Labors::SMITHING {
                "Smithing"
            } else {
                "Crafting"
            },
            shop.min_skill,
            shop.max_skill
        ),
    ));
    lines.push(edit(
        ShopEdit::LeastSkill(true),
        "Raise least skill".to_string(),
    ));
    lines.push(edit(
        ShopEdit::LeastSkill(false),
        "Lower least skill".to_string(),
    ));
    lines.push(edit(
        ShopEdit::MostSkill(true),
        "Raise most skill".to_string(),
    ));
    lines.push(edit(
        ShopEdit::MostSkill(false),
        "Lower most skill".to_string(),
    ));
    if shop.orders > 0 && world.qualified_crafters(at) == 0 {
        lines.push((
            None,
            "Nobody qualifies: check skill and workers".to_string(),
        ));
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
    section(&mut lines, "Unassigned", &unassigned, row);
    section(&mut lines, "Assigned", &rest, row);
    lines
}

/// The write orders of a scriptorium: what is queued, buttons to queue a
/// book or a copy, and why the first one waits.
fn writing_lines(world: &World, view: &View, at: Pos) -> Vec<PanelLine> {
    let Some(shop) = world.workshops().get(&at) else {
        return Vec::new();
    };
    let medium = view.write_medium;
    let edit = |edit: ShopEdit, label: String| (Some(Action::Shop(at, edit)), label);
    let mut lines = vec![
        (None, format!("Books queued: {}", shop.writes.len())),
        edit(ShopEdit::NextMedium, format!("Medium: {}", medium.name())),
    ];
    for (kind, label) in [
        (WriteKind::History, "Write history"),
        (WriteKind::Lore, "Write lore"),
        (WriteKind::Belief, "Write belief"),
        (WriteKind::Map, "Write map"),
        (WriteKind::Spells, "Write spells"),
    ] {
        lines.push(edit(ShopEdit::Write(kind, medium), label.to_string()));
    }
    let books = &world.people().lore.books;
    for (id, book) in books
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, b)| !b.destroyed)
        .take(COPY_ROWS)
    {
        lines.push(edit(
            ShopEdit::Write(WriteKind::Copy(id as u32), medium),
            format!("Copy {}", ascii(&book.title)),
        ));
    }
    let tongues = world.tongues();
    for (id, book) in books
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, b)| !b.destroyed)
        .take(COPY_ROWS)
    {
        for &to in tongues.iter().filter(|&&t| t != book.language) {
            lines.push(edit(
                ShopEdit::Write(WriteKind::Translate(id as u32, to), medium),
                format!("Translate {} to {}", ascii(&book.title), to.name()),
            ));
        }
    }
    for order in &shop.writes {
        let what = match order.kind {
            WriteKind::History => "history".to_string(),
            WriteKind::Lore => "lore".to_string(),
            WriteKind::Belief => "belief".to_string(),
            WriteKind::Map => "map".to_string(),
            WriteKind::Spells => "spells".to_string(),
            WriteKind::Copy(id) => format!("copy of {}", ascii(&books[id as usize].title)),
            WriteKind::Translate(id, to) => {
                format!("{} in {}", ascii(&books[id as usize].title), to.name())
            }
        };
        lines.push((None, format!("Queued: {what}, {}", order.medium.name())));
    }
    if let Some(why) = world.write_blocker(at) {
        lines.push((None, format!("Waiting: {why}")));
    }
    if !shop.writes.is_empty() {
        lines.push(edit(ShopEdit::ClearWrites, "Clear books".to_string()));
    }
    lines
}

/// The text with anything outside ASCII shown as `?`, as the font has no more.
fn ascii(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect()
}

/// Books a scriptorium page offers to copy.
const COPY_ROWS: usize = 6;

fn title_of(kind: WorkshopKind) -> String {
    let name = piece_name(Piece::Furniture(Furniture::Workshop(kind)));
    let mut chars = name.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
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
    let mut lines = vec![(None, title.to_string())];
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

/// A library's value and its books, each a row that opens the book.
fn library_page(world: &World, zone: sim::ZoneId) -> Vec<PanelLine> {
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
    ];
    let mut books: Vec<sim::BookId> = room
        .area
        .positions()
        .flat_map(|p| world.items_at(p).iter().copied())
        .filter_map(|id| world.items().get(id)?.book)
        .collect();
    books.sort_unstable();
    for id in books {
        let mut text = hud::book_text(world, id);
        let language = world.people().lore.books[id as usize].language;
        if !world.anyone_reads(language) {
            text += &format!(" (no reader knows {})", language.name());
        }
        lines.push((Some(Action::OpenBook(id)), text));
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
    lines
}

/// A book's title, who wrote it and what it tells, plainly.
fn book_page(world: &World, id: sim::BookId) -> Vec<PanelLine> {
    let Some(book) = world.people().lore.books.get(id as usize) else {
        return Vec::new();
    };
    let names = legends::names_of_world(world);
    let mut lines = vec![
        (None, hud::book_text(world, id)),
        (None, format!("Language: {}", book.language.name())),
    ];
    if world.read_books().contains(&id) {
        lines.push((None, "Read by the colony".to_string()));
    }
    for (at, &what) in book.contents.iter().enumerate() {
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
