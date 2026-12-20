//! The world panel and its faction, diplomacy and town pages.

use super::*;

/// A faction's or a town's page: its name, what is known, actions, Back.
pub(crate) fn world_page_lines(sim: &Sim, view: &View, page: hud::WorldPage) -> Vec<PanelLine> {
    let world = &sim.world;
    let mut lines = match page {
        hud::WorldPage::Faction(f) => faction_page(world, f),
        hud::WorldPage::Town(t) => town_page(world, view, t),
        hud::WorldPage::Diplomacy => diplomacy_page(world),
    };
    lines.push((Some(Action::Back), "Back".to_string()));
    lines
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
    let mut lines = vec![
        (None, "War".to_string()),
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
    ];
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

pub(crate) fn town_page(world: &World, view: &View, t: sim::SettlementId) -> Vec<PanelLine> {
    let map = world.world_map();
    let town = &map.settlements[usize::from(t)];
    let faction = &map.factions[usize::from(town.faction)];
    let standing = sim::standing(map.standing[usize::from(town.faction)]);
    let mut lines = vec![
        (None, format!("Town of {}", town.name)),
        (None, hud::way_text(map, t)),
        (
            None,
            format!("{} living", world.people().living_at(sim::Home::Town(t))),
        ),
        (
            Some(Action::Page(hud::WorldPage::Faction(town.faction))),
            format!("{}: {standing}", faction.name),
        ),
        (
            Some(Action::CycleOffer),
            format!("Offer: {}", view.offer.name()),
        ),
    ];
    lines.extend(request_line(world, t).map(|l| (None, l)));
    let envoy = view.picked_envoy(world);
    if let Some(c) = envoy.and_then(|c| world.citizens().get(c)) {
        lines.push((
            Some(Action::CycleEnvoy),
            format!("Envoy: {}", hud::citizen_name(world, c)),
        ));
    }
    let blocked = match envoy {
        Some(c) => world.envoy_blocked(c, t),
        None if map.days_away[usize::from(t)].is_none() => Some("Across water"),
        None => Some("Needs an adult citizen"),
    };
    lines.push(match blocked {
        Some(why) => (None, format!("Send envoy: {why}")),
        None => (Some(Action::SendEnvoy), "Send envoy".to_string()),
    });
    lines
}
