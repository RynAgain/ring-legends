//! The Fort plan buttons: one per phase of `sim::fortplan::plan`, each
//! previewed as ghosts and placed with Accept, through `PlaceFortPhase`.

use std::sync::OnceLock;

use sim::{Command, FortFit, World, fortplan};

use crate::planner::FixPreview;
use crate::{Action, Sim, View};

/// What the player has looked at: the fit found for the preview (the world
/// keeps its own once a phase is placed) and what stands in the way of the
/// phase last previewed.
#[derive(Default)]
pub(crate) struct FortUi {
    fit: Option<(u64, FortFit)>,
    way: Option<(u8, Vec<String>)>,
}

/// Each phase's name and what it builds, worked out once.
fn summaries() -> &'static [(&'static str, String)] {
    static CACHE: OnceLock<Vec<(&'static str, String)>> = OnceLock::new();
    CACHE.get_or_init(|| {
        fortplan::plan()
            .iter()
            .map(|p| {
                let s = p.stats();
                let text = format!(
                    "{} dig tiles, {} walls, {} beds, {} benches, {} other pieces on {} levels",
                    s.dig,
                    s.walls,
                    s.beds,
                    s.benches,
                    s.other_furniture,
                    s.levels.len()
                );
                (p.name, text)
            })
            .collect()
    })
}

/// The phase names, in plan order.
pub(crate) fn names() -> Vec<&'static str> {
    summaries().iter().map(|s| s.0).collect()
}

/// Whether the phase's button can be pressed now.
pub(crate) fn enabled(world: &World, phase: u8) -> bool {
    world.fort_phase_blocked(usize::from(phase)).is_none()
}

fn fit(sim: &Sim, view: &View) -> Option<FortFit> {
    sim.world.fort_run().fit().cloned().or_else(|| {
        view.fort
            .fit
            .as_ref()
            .filter(|(era, _)| *era == sim.era)
            .map(|(_, f)| f.clone())
    })
}

/// A click on a phase button: its ghosts and an Accept that places it, or
/// the reason it cannot be placed.
pub(crate) fn click(sim: &Sim, view: &mut View, phase: u8) {
    view.fix = None;
    if let Some(why) = sim.world.fort_phase_blocked(usize::from(phase)) {
        view.status = Some(why);
        return;
    }
    let fit = match fit(sim, view) {
        Some(f) => f,
        None => {
            let Some(f) = sim.world.fort_fit() else {
                view.status = Some("No flat ground near the embark centre".to_string());
                return;
            };
            view.fort.fit = Some((sim.era, f.clone()));
            f
        }
    };
    let phases = fit.phases();
    let Some(ph) = phases.get(usize::from(phase)) else {
        return;
    };
    view.fort.way = Some((phase, sim.world.fort_in_the_way(&fit, usize::from(phase))));
    let rooms = ph
        .parts
        .iter()
        .filter(|p| p.wave == 0)
        .map(|p| (p.stamp.clone(), p.anchor(fit.origin)))
        .collect();
    view.act(Action::Goto(fit.origin));
    let needs = sim.world.fort_needs(&fit);
    if !needs.is_empty() {
        view.status = Some(format!("The plan needs {}", needs.join(" and ")));
    }
    view.fix = Some(FixPreview {
        label: format!("place {}", ph.name),
        commands: vec![Command::PlaceFortPhase { phase }],
        rooms,
        digs: Vec::new(),
        farms: Vec::new(),
    });
}

/// The words over a phase button: what it builds, why it is off, what is
/// in the way and what the kit lacks.
pub(crate) fn tip(sim: &Sim, view: &View, phase: u8) -> String {
    let Some((name, what)) = summaries().get(usize::from(phase)) else {
        return String::new();
    };
    let mut out = vec![format!("{name}: {what}")];
    match sim.world.fort_phase_blocked(usize::from(phase)) {
        Some(why) => out.push(format!("Off: {why}")),
        None => out.push("Click to preview it, then Accept".to_string()),
    }
    if let Some((p, lines)) = &view.fort.way
        && *p == phase
    {
        out.extend(lines.iter().map(|l| format!("In the way: {l}")));
    }
    if let Some(f) = fit(sim, view) {
        let needs = sim.world.fort_needs(&f);
        if !needs.is_empty() {
            out.push(format!("Needs {}, or the plan stalls", needs.join(" and ")));
        }
    }
    if let Some(s) = sim.world.fort_status() {
        out.push(s);
    }
    out.join("\n")
}
