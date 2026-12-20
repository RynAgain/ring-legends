//! The posts, nobles and guilds rows.

use super::*;

/// Each post with its holder and a remove button, then the citizens
/// to appoint to the post picked.
pub(crate) fn post_rows(world: &World, picked: Option<Post>) -> Vec<PanelRow> {
    let current = picked.unwrap_or(Post::ALL[0]);
    let mut rows: Vec<PanelRow> = vec![vec![(None, "Posts (4)".to_string())]];
    for post in Post::ALL {
        let mark = if post == current { "> " } else { "" };
        let who = world
            .holder(post)
            .and_then(|id| world.citizens().get(id))
            .map_or("empty".to_string(), |c| hud::citizen_name(world, c));
        if !post.appointable() {
            let title = world.rank().title();
            rows.push(vec![(None, format!("{title}: {who}"))]);
            continue;
        }
        let mut row = vec![(
            Some(Action::PickPost(post)),
            format!("{mark}{}: {who}", post.name()),
        )];
        if world.has_post(post) {
            row.push((Some(Action::Dismiss(post)), "Remove".to_string()));
        }
        rows.push(row);
    }
    rows.extend(noble_rows(world));
    rows.extend(guild_rows(world));
    rows.push(vec![(None, format!("Appoint {}", current.name()))]);
    rows.push(vec![(None, current.unlocks().to_string())]);
    let mut all: Vec<_> = world
        .citizens()
        .iter()
        .filter(|(id, _)| world.can_appoint(*id) && world.post_of(*id) != Some(Post::Noble))
        .collect();
    all.sort_by_key(|(_, c)| c.arrived);
    for (id, c) in all {
        let held = world
            .post_of(id)
            .map_or(String::new(), |p| format!(" ({})", p.name()));
        rows.push(vec![(
            Some(Action::Appoint(current, id)),
            format!("{}{held}", hud::citizen_name(world, c)),
        )]);
    }
    rows
}

/// The rank, the noble's demand with what failing costs and when, and
/// the policy toggle.
pub(crate) fn noble_rows(world: &World) -> Vec<PanelRow> {
    let rank = world.rank();
    let mut rows: Vec<PanelRow> = vec![vec![(None, hud::rank_line(world))]];
    if let Some(d) = world.demand() {
        rows.push(vec![(None, hud::demand_line(world, d))]);
        rows.push(vec![(None, hud::demand_cost(world, d))]);
        rows.push(vec![(Some(Action::RefuseDemand), "Refuse".to_string())]);
    } else if world.noble().is_some() {
        rows.push(vec![(
            None,
            format!("The {} asks nothing now", rank.title()),
        )]);
    }
    let on = if world.allows_bans() { "yes" } else { "no" };
    rows.push(vec![(
        Some(Action::ToggleBans),
        format!("Allow export bans: {on}"),
    )]);
    rows
}

/// Each guild with its demand and what failing costs, then its members
/// to click.
pub(crate) fn guild_rows(world: &World) -> Vec<PanelRow> {
    let mut rows: Vec<PanelRow> = Vec::new();
    for g in world.guilds() {
        rows.push(vec![(None, hud::guild_line(world, g))]);
        if let Some(cost) = hud::guild_cost(g) {
            rows.push(vec![(None, cost)]);
        }
        for chunk in g.members.chunks(3) {
            rows.push(
                chunk
                    .iter()
                    .filter_map(|&id| Some((id, world.citizens().get(id)?)))
                    .map(|(id, c)| (Some(Action::SelectCitizen(id)), hud::citizen_name(world, c)))
                    .collect(),
            );
        }
    }
    rows
}

pub(crate) fn post_lines(world: &World) -> Vec<(Option<Action>, String)> {
    post_rows(world, None)
        .into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}
