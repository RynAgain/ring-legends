//! The world panel and its faction, diplomacy and town pages.

use super::*;
use crate::ui::{Block, Cell, Row, Tone, widgets};

/// A faction's or a town's page: its name, what is known, actions, Back.
/// The town page is blocks, with the treaty and envoy picked from lists;
/// the others are their lines.
pub(crate) fn world_page_page(sim: &Sim, view: &View, page: hud::WorldPage) -> Page {
    let world = &sim.world;
    let back = Block::Line(vec![widgets::button("Back", Action::Back)]);
    let mut blocks = match page {
        hud::WorldPage::Town(t) => town_blocks(world, view, t),
        hud::WorldPage::Faction(f) => line_blocks(faction_page(world, f)),
        hud::WorldPage::Diplomacy => line_blocks(diplomacy_page(world)),
    };
    blocks.push(back);
    Page { blocks }
}

/// The world panel's list: realms, towns and what they ask, each a link
/// to its page.
pub(crate) fn world_list_page(world: &World) -> Page {
    let mut blocks = vec![Block::Header(Cell::text("World (F4)"))];
    blocks.extend(hud::world_lines(world).into_iter().map(|(page, line)| {
        let cell = Cell::new(page.map(Action::Page), line);
        Block::Line(vec![if page.is_some() {
            cell.tone(Tone::Link)
        } else {
            cell
        }])
    }));
    Page { blocks }
}

pub(crate) fn world_page_lines(sim: &Sim, view: &View, page: hud::WorldPage) -> Vec<PanelLine> {
    world_page_page(sim, view, page)
        .flatten()
        .into_iter()
        .flatten()
        .collect()
}

/// Lines as one block each, the first the title.
fn line_blocks(lines: Vec<PanelLine>) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for (action, label) in lines {
        blocks.push(if blocks.is_empty() {
            Block::Header(Cell::text(label))
        } else {
            Block::Line(vec![Cell::new(action, label)])
        });
    }
    blocks
}

pub(crate) fn faction_page(world: &World, f: sim::FactionId) -> Vec<PanelLine> {
    let map = world.world_map();
    let faction = &map.factions[usize::from(f)];
    let mut lines = vec![
        (None, faction.name.clone()),
        (
            None,
            format!("Standing: {}", sim::standing(map.standing[usize::from(f)])),
        ),
        (None, format!("Traps known: {}", world.traps_known_to(f))),
    ];
    let opinion = hud::opinion_line(world, f);
    if !opinion.is_empty() {
        lines.push((None, opinion));
    }
    let mut towns = faction.towns.clone();
    towns.sort_by_key(|&t| map.days_away[usize::from(t)].unwrap_or(u32::MAX));
    for t in towns {
        let row = hud::town_row(world, t);
        lines.push((Some(Action::Page(hud::WorldPage::Town(t))), row));
    }
    lines.extend(hostility_lines(world, f));
    let mut held = map.treaties.iter().filter(|t| t.faction == f).peekable();
    if held.peek().is_none() {
        lines.push((None, "No treaties".to_string()));
    }
    for t in held {
        lines.push((
            None,
            format!("{}: {}", t.kind.name(), hud::time_left(world, t)),
        ));
    }
    lines
}

/// What the colony may do about a realm's hostility, with the effects
/// on the buttons, and the war if there is one.
pub(crate) fn hostility_lines(world: &World, f: sim::FactionId) -> Vec<PanelLine> {
    let mut lines = Vec::new();
    if world.world_map().declared(f) {
        lines.push((None, "Declared Hostile".to_string()));
    }
    lines.extend(war_lines(world, f));
    lines.push(match world.declare_blocked(f) {
        None => (
            Some(Action::Declare(f)),
            "Declare Hostile: ends treaties, more raids, no caravans or migrants".to_string(),
        ),
        Some(why) => (None, format!("Declare Hostile: {why}")),
    });
    let price = world.peace_price(f);
    let cost = if price > 0 {
        format!("pay goods worth {price}")
    } else {
        "ends hostility, standing wary".to_string()
    };
    let verb = if world.at_war_with(f) {
        "Sue for peace"
    } else {
        "Make peace"
    };
    lines.push(match world.peace_blocked(f) {
        None => (Some(Action::MakePeace(f)), format!("{verb}: {cost}")),
        Some(why) => (None, format!("{verb}: {why}")),
    });
    lines
}

/// The war with a realm: how tired it is, the battles, and any terms.
pub(crate) fn war_lines(world: &World, f: sim::FactionId) -> Vec<PanelLine> {
    let Some(w) = world.world_map().war_with(f) else {
        return Vec::new();
    };
    let filled = usize::from(w.exhaustion) / 10;
    let over = world
        .war_words(f)
        .map(|why| (None, format!("Fought {why}")));
    let mut lines = vec![(None, "War".to_string())];
    lines.extend(over);
    lines.extend([
        (
            None,
            format!(
                "Exhaustion [{}{}] {}",
                "#".repeat(filled),
                "-".repeat(10 - filled),
                w.exhaustion
            ),
        ),
        (
            None,
            format!(
                "{} battles, {} of theirs fell, goods worth {} lost, quiet {} days",
                w.battles,
                w.enemy_losses,
                w.colony_losses,
                world.quiet_days(w)
            ),
        ),
    ]);
    if let Some(tribute) = w.terms {
        lines.push((
            None,
            format!("They offer tribute worth {tribute} to end it"),
        ));
        for (reply, verb) in [
            (sim::TermsReply::Accept, "Accept terms"),
            (sim::TermsReply::Refuse, "Refuse terms"),
            (sim::TermsReply::Demand, "Demand more"),
        ] {
            lines.push((Some(Action::Terms(f, reply)), verb.to_string()));
        }
    }
    lines
}

/// "Asks 20 wood in 12 days", or none.
pub(crate) fn request_line(world: &World, town: sim::SettlementId) -> Option<String> {
    let r = world.world_map().request_of(town)?;
    let days = world.request_days_left(r);
    Some(format!(
        "Asks {} {} in {days} day{}",
        r.amount,
        render::material_name(r.material),
        if days == 1 { "" } else { "s" }
    ))
}

/// Realms, standing, treaties, hostility, open requests and the liaison.
pub(crate) fn diplomacy_page(world: &World) -> Vec<PanelLine> {
    let map = world.world_map();
    let mut lines = vec![(None, "Diplomacy".to_string())];
    lines.push(
        match world
            .holder(Post::Liaison)
            .and_then(|id| world.citizens().get(id))
        {
            Some(c) => (
                None,
                format!(
                    "Liaison: {}, envoys +{}%",
                    hud::citizen_name(world, c),
                    (world.envoy_pull() * 100.0).round() as i32
                ),
            ),
            None => (None, "No liaison (appoint one under Posts)".to_string()),
        },
    );
    for (f, faction) in map.factions.iter().enumerate() {
        if faction.is_warren() {
            continue;
        }
        let f = f as sim::FactionId;
        let held: Vec<String> = map
            .treaties
            .iter()
            .filter(|t| t.faction == f)
            .map(|t| t.kind.name().to_string())
            .collect();
        lines.push((
            Some(Action::Page(hud::WorldPage::Faction(f))),
            format!(
                "{}: {}{}, {}",
                faction.name,
                sim::standing(map.standing[usize::from(f)]),
                if world.at_war_with(f) {
                    " (at war)"
                } else if map.declared(f) {
                    " (declared Hostile)"
                } else {
                    ""
                },
                if held.is_empty() {
                    "no treaties".to_string()
                } else {
                    held.join(", ")
                }
            ),
        ));
        let opinion = hud::opinion_line(world, f);
        if !opinion.is_empty() {
            lines.push((None, format!("  {opinion}")));
        }
        for &t in &faction.towns {
            if let Some(ask) = request_line(world, t) {
                lines.push((
                    Some(Action::Page(hud::WorldPage::Town(t))),
                    format!("  {}: {ask}", map.settlements[usize::from(t)].name),
                ));
            }
        }
    }
    lines
}

/// A town: how far, who lives there, the treaty to offer and the envoy
/// to send, each picked from a list.
fn town_blocks(world: &World, view: &View, t: sim::SettlementId) -> Vec<Block> {
    let map = world.world_map();
    let town = &map.settlements[usize::from(t)];
    let faction = &map.factions[usize::from(town.faction)];
    let standing = sim::standing(map.standing[usize::from(town.faction)]);
    let offers: Vec<(&str, Action, bool)> = sim::TreatyKind::ALL
        .iter()
        .map(|&k| (k.name(), Action::PickOffer(k), k == view.offer))
        .collect();
    let mut blocks = vec![
        Block::Header(Cell::text(format!("Town of {}", town.name))),
        Block::Note(hud::way_text(map, t), Tone::Normal),
        Block::Note(
            format!("{} living", world.people().living_at(sim::Home::Town(t))),
            Tone::Normal,
        ),
        Block::Line(vec![widgets::link(
            &format!("{}: {standing}", faction.name),
            Action::Page(hud::WorldPage::Faction(town.faction)),
        )]),
        Block::Line(vec![Cell::new(
            Some(Action::CycleOffer),
            format!("Offer: {}", view.offer.name()),
        )]),
        widgets::radio(&offers),
    ];
    blocks.extend(request_line(world, t).map(|l| Block::Note(l, Tone::Warn)));
    let envoy = view.picked_envoy(world);
    if let Some(c) = envoy.and_then(|c| world.citizens().get(c)) {
        blocks.push(Block::Line(vec![Cell::new(
            Some(Action::CycleEnvoy),
            format!("Envoy: {}", hud::citizen_name(world, c)),
        )]));
    }
    let blocked = match envoy {
        Some(c) => world.envoy_blocked(c, t),
        None if map.days_away[usize::from(t)].is_none() => Some("Across water"),
        None => Some("Needs an adult citizen"),
    };
    blocks.push(Block::Line(vec![match blocked {
        Some(why) => Cell::text(format!("Send envoy: {why}")).tone(Tone::Warn),
        None => widgets::button("Send envoy", Action::SendEnvoy),
    }]));
    blocks.extend(envoy_list(world, envoy));
    blocks
}

/// The adults who could go, the one picked lit.
fn envoy_list(world: &World, picked: Option<CitizenId>) -> Vec<Block> {
    let rows: Vec<Row> = View::adults(world)
        .into_iter()
        .filter_map(|id| Some((id, world.citizens().get(id)?)))
        .map(|(id, c)| Row {
            action: None,
            cells: vec![widgets::toggle(
                &hud::citizen_name(world, c),
                picked == Some(id),
                Action::PickEnvoy(id),
            )],
            flat: None,
        })
        .collect();
    if rows.is_empty() {
        return Vec::new();
    }
    vec![
        Block::Section("Envoys".to_string()),
        widgets::table(&[("", 300.0)], rows),
    ]
}
