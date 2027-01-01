//! The side panels, each a list of rows the player can click.

use super::*;
use crate::ui::Page;

mod auto_fort;
mod burrows;
mod citizens;
#[cfg(test)]
mod colony_world_tests;
pub(crate) mod debug;
#[cfg(test)]
mod debug_tests;
mod help;
mod history;
mod justice;
pub(crate) mod materials;
mod needs;
mod news;
mod posts;
mod settings;
pub(crate) mod stock;
mod storyteller;
mod trade;
mod work;
mod world;

pub(crate) use auto_fort::*;
pub(crate) use burrows::*;
pub(crate) use citizens::*;
pub(crate) use debug::{Cheat, DebugTool, debug_page};
pub(crate) use help::*;
pub(crate) use history::*;
pub(crate) use justice::*;
pub(crate) use needs::*;
pub(crate) use news::*;
pub(crate) use posts::*;
pub(crate) use settings::*;
pub(crate) use stock::*;
pub(crate) use storyteller::*;
pub(crate) use trade::*;
pub(crate) use work::*;
pub(crate) use world::*;

/// Lines of the open side panel, each a button when it has an action.
pub(crate) fn panel_lines(sim: &Sim, panel: Panel) -> Vec<(Option<Action>, String)> {
    match panel {
        Panel::Citizens => {
            let mut lines = vec![(None, "Citizens (F2)".to_string())];
            lines.extend(
                hud::citizen_lines(&sim.world, false)
                    .into_iter()
                    .map(|(id, line)| (Some(Action::SelectCitizen(id)), line)),
            );
            lines
        }
        Panel::Stock => stock_page(sim)
            .flatten()
            .into_iter()
            .map(|row| {
                (
                    None,
                    row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
                )
            })
            .collect(),
        Panel::Work => work_lines(&sim.world),
        Panel::Burrows => burrow_lines(&sim.world),
        Panel::Squads => rows_as_lines(squads::rows(&sim.world, None, None)),
        Panel::Roles => rows_as_lines(roles::rows(&sim.world, &roles::State::default(), None)),
        Panel::Missions => rows_as_lines(missions::rows(&sim.world, &missions::Draft::default())),
        Panel::Posts => rows_as_lines(post_rows(&sim.world, None)),
        Panel::Justice => rows_as_lines(justice_rows(&sim.world, None)),
        Panel::Trade => rows_as_lines(trade_rows(&sim.world)),
        Panel::History => Vec::new(),
        Panel::News => rows_as_lines(news_page(&sim.watch, true).flatten()),
        Panel::Settings => rows_as_lines(settings_rows(&feel::Feel::default(), false)),
        Panel::Storyteller => rows_as_lines(storyteller_rows(&sim.world)),
        Panel::Debug => rows_as_lines(
            debug_page(&sim.world, sim.era, &Default::default(), Tool::Select, None).flatten(),
        ),
        Panel::AutoFort => rows_as_lines(auto_fort_rows(&sim.world)),
        Panel::Needs => rows_as_lines(planner::rows(None, None)),
        Panel::Housing => rows_as_lines(homes::rows(&sim.world)),
        Panel::Spells => rows_as_lines(spells::rows(&sim.world)),
        Panel::Stamps | Panel::Assign | Panel::Materials | Panel::Units | Panel::StampPick => {
            Vec::new()
        }
        Panel::World => world_list_page(&sim.world)
            .flatten()
            .into_iter()
            .flatten()
            .collect(),
    }
}

/// Lines of the side panel: a workshop's or bedroom's page when one is
/// open, else the open panel.
#[cfg(test)]
pub(crate) fn side_lines(sim: &Sim, view: &View) -> Vec<PanelLine> {
    match view.site_page {
        Some(page) => pages::site_page_lines(&sim.world, view, page),
        None => view
            .panel
            .map_or_else(Vec::new, |p| shown_lines(sim, view, p)),
    }
}

/// Lines of the open panel, with a world page when one is open.
pub(crate) fn shown_lines(sim: &Sim, view: &View, panel: Panel) -> Vec<PanelLine> {
    match (panel, view.world_page) {
        (Panel::World, Some(page)) => world_page_lines(sim, view, page),
        _ => panel_lines(sim, panel),
    }
}

/// A side panel line, and what clicking it does.
pub(crate) type PanelLine = (Option<Action>, String);

/// A side panel row: one or more cells, each with what clicking it does.
pub(crate) type PanelRow = Vec<PanelLine>;

/// The rows of the side panel. The work grid and burrows have several
/// cells a row; other panels and pages have one.
#[cfg(test)]
pub(crate) fn side_rows(sim: &Sim, view: &View) -> Vec<PanelRow> {
    match view.site_page {
        Some(page) => pages::site_page_rows(&sim.world, view, page),
        None => side_page(sim, view).flatten(),
    }
}

/// The page of the hub panel: a site's page opens in the inspector, not
/// here. Panels built as pages return them; every other panel is its old
/// rows drawn as they were.
pub(crate) fn side_page(sim: &Sim, view: &View) -> Page {
    match view.panel {
        Some(Panel::Citizens) => {
            let typing =
                (view.editing == Some(Field::CitizenFilter)).then_some(view.typed.as_str());
            return citizens_page(
                &sim.world,
                view.attention_sort,
                &view.citizen_filter,
                typing,
            );
        }
        Some(Panel::Stock) => return stock_page(sim),
        Some(Panel::Work) => return work_page(&sim.world, view.attention_sort),
        Some(Panel::Burrows) => {
            let typed = (view.editing == Some(Field::BurrowName)).then_some(view.typed.as_str());
            return burrow_page(&sim.world, view.burrow, typed);
        }
        Some(Panel::Squads) => {
            let typed = (view.editing == Some(Field::SquadName)).then_some(view.typed.as_str());
            return squads::page(&sim.world, view.squad, typed);
        }
        Some(Panel::Roles) => {
            let typed = (view.editing == Some(Field::RoleName)).then_some(view.typed.as_str());
            return roles::page(&sim.world, &view.roles, typed);
        }
        Some(Panel::Housing) => return homes::page(&sim.world),
        Some(Panel::Spells) => return spells::page(&sim.world),
        Some(Panel::Units) => {
            let typing = (view.editing == Some(Field::UnitFind)).then_some(view.typed.as_str());
            return units::page(&sim.world, view, typing);
        }
        Some(Panel::Stamps) => return crate::suggest::library_page(view),
        Some(Panel::Assign) => return crate::suggest::assign_page(&sim.world, view),
        Some(Panel::Materials) => return materials::page(&sim.world, view),
        Some(Panel::StampPick) => return crate::suggest::pick_page(view),
        Some(Panel::Posts) => return post_page(&sim.world, view.post),
        Some(Panel::Justice) => return justice_page(&sim.world, view.crime),
        Some(Panel::Trade) => return trade_page(&sim.world),
        Some(Panel::News) => return news_page(&sim.watch, view.news_filters),
        Some(Panel::Settings) if view.keys_page => {
            return keys::page(&view.binds, view.rebinding);
        }
        Some(Panel::Settings) => return settings_page(&view.feel, view.debug),
        Some(Panel::Storyteller) => return storyteller_page(&sim.world),
        Some(Panel::Debug) => {
            return debug_page(&sim.world, sim.era, &view.cheats, view.tool, view.selected);
        }
        Some(Panel::AutoFort) => return auto_fort_page(&sim.world),
        Some(Panel::Needs) => return needs_page(view.needs.as_ref(), view.fix_row),
        Some(Panel::World) => {
            return match view.world_page {
                Some(page) => world_page_page(sim, view, page),
                None => world_list_page(&sim.world),
            };
        }
        _ => {}
    }
    Page::from_rows(legacy_rows(sim, view))
}

fn legacy_rows(sim: &Sim, view: &View) -> Vec<PanelRow> {
    {
        match view.panel {
            Some(Panel::Missions) => return missions::rows(&sim.world, &view.mission),
            Some(Panel::History) => return history_rows(&sim.world, view),
            _ => {}
        }
    }
    let lines = view
        .panel
        .map_or_else(Vec::new, |p| shown_lines(sim, view, p));
    lines.into_iter().map(|l| vec![l]).collect()
}

pub(crate) fn rows_as_lines(rows: Vec<PanelRow>) -> Vec<PanelLine> {
    rows.into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}

#[cfg(test)]
mod icon_tray_tests;
#[cfg(test)]
mod stamp_room_tests;
