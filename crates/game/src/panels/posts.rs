//! The posts, nobles and guilds panel.

use super::*;
use crate::ui::{Block, Cell, Row, Tone, widgets};

fn row(cells: Vec<Cell>) -> Row {
    Row {
        action: None,
        cells,
        flat: None,
    }
}

/// A row a post: the post and its holder (the one picked lit), and a
/// remove button when held.
fn post_row(world: &World, post: Post, current: Post) -> Row {
    let who = world
        .holder(post)
        .and_then(|id| world.citizens().get(id))
        .map_or("empty".to_string(), |c| hud::citizen_name(world, c));
    if !post.appointable() {
        let title = if post == Post::Noble {
            world.noble_title()
        } else {
            post.name()
        };
        return row(vec![Cell::text(format!("{title}: {who}"))]);
    }
    let mark = if post == current { "> " } else { "" };
    let mut cells = vec![widgets::toggle(
        &format!("{mark}{}: {who}", post.name()),
        post == current,
        Action::PickPost(post),
    )];
    if world.has_post(post) {
        cells.push(widgets::button("Remove", Action::Dismiss(post)));
    }
    row(cells)
}

/// Each post with its holder and a remove button, then the citizens
/// to appoint to the post picked.
pub(crate) fn post_page(world: &World, picked: Option<Post>) -> Page {
    let current = picked.unwrap_or(Post::Manager);
    let posts: Vec<Row> = Post::ALL
        .iter()
        .map(|&post| post_row(world, post, current))
        .collect();
    let mut blocks = widgets::frame("Posts (4)", vec![widgets::table(&[("", 330.0)], posts)]);
    blocks.extend(election_blocks(world));
    blocks.extend(noble_blocks(world));
    blocks.extend(post_demand_blocks(world));
    blocks.extend(guild_blocks(world));
    blocks.push(Block::Section(format!("Appoint {}", current.name())));
    blocks.push(Block::Note(current.unlocks().to_string(), Tone::Dim));
    let mut all: Vec<_> = world
        .citizens()
        .iter()
        .filter(|(id, _)| {
            world.can_appoint(*id) && world.post_of(*id).is_none_or(Post::appointable)
        })
        .collect();
    all.sort_by_key(|(_, c)| c.arrived);
    let people: Vec<Row> = all
        .into_iter()
        .map(|(id, c)| {
            let held = world
                .post_of(id)
                .map_or(String::new(), |p| format!(" ({})", p.name()));
            row(vec![widgets::button(
                &format!("{}{held}", hud::citizen_name(world, c)),
                Action::Appoint(current, id),
            )])
        })
        .collect();
    blocks.push(widgets::table(&[("", 330.0)], people));
    Page { blocks }
}

pub(crate) fn post_rows(world: &World, picked: Option<Post>) -> Vec<PanelRow> {
    post_page(world, picked).flatten()
}

/// When the next election is and the votes of the last, each name to click.
fn election_blocks(world: &World) -> Vec<Block> {
    let mut blocks: Vec<Block> = hud::election_line(world)
        .map(|line| Block::Note(line, Tone::Normal))
        .into_iter()
        .collect();
    for &(id, votes) in world.leader_votes() {
        if let Some(c) = world.citizens().get(id) {
            let s = if votes == 1 { "" } else { "s" };
            blocks.push(Block::Line(vec![widgets::link(
                &format!("{}: {votes} vote{s}", hud::citizen_name(world, c)),
                Action::SelectCitizen(id),
            )]));
        }
    }
    blocks
}

/// The rank, the noble's demand with what failing costs and when, and
/// the policy toggle.
fn noble_blocks(world: &World) -> Vec<Block> {
    let mut blocks = vec![Block::Note(hud::rank_line(world), Tone::Normal)];
    blocks.extend(hud::court_line(world).map(|line| Block::Note(line, Tone::Normal)));
    if let Some(d) = world.demand() {
        blocks.push(Block::Note(hud::demand_line(world, d), Tone::Warn));
        blocks.push(Block::Note(hud::demand_cost(world, d), Tone::Dim));
        blocks.push(Block::Line(vec![widgets::button(
            "Refuse",
            Action::RefuseDemand,
        )]));
    } else if world.noble().is_some() {
        blocks.push(Block::Note(
            format!("The {} asks nothing now", world.noble_title()),
            Tone::Dim,
        ));
    }
    let on = if world.allows_bans() { "yes" } else { "no" };
    blocks.push(Block::Line(vec![widgets::toggle(
        &format!("Allow export bans: {on}"),
        world.allows_bans(),
        Action::ToggleBans,
    )]));
    blocks
}

/// Each post holder's demand, what failing costs, and a way to refuse.
fn post_demand_blocks(world: &World) -> Vec<Block> {
    let mut blocks = Vec::new();
    for d in world.post_demands() {
        blocks.push(Block::Note(hud::post_demand_line(world, d), Tone::Warn));
        blocks.push(Block::Note(hud::post_demand_cost(world, d), Tone::Dim));
        if world.holder(d.post).is_some() {
            blocks.push(Block::Line(vec![widgets::button(
                "Refuse",
                Action::RefusePostDemand(d.post),
            )]));
        }
    }
    blocks
}

/// Each guild with its demand and what failing costs, then its members
/// to click.
fn guild_blocks(world: &World) -> Vec<Block> {
    let mut blocks = Vec::new();
    for g in world.guilds() {
        blocks.push(Block::Note(hud::guild_line(world, g), Tone::Normal));
        if let Some(cost) = hud::guild_cost(g) {
            blocks.push(Block::Note(cost, Tone::Dim));
        }
        for chunk in g.members.chunks(3) {
            blocks.push(Block::Line(
                chunk
                    .iter()
                    .filter_map(|&id| Some((id, world.citizens().get(id)?)))
                    .map(|(id, c)| {
                        widgets::link(&hud::citizen_name(world, c), Action::SelectCitizen(id))
                    })
                    .collect(),
            ));
        }
    }
    blocks
}
