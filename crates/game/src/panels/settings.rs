//! The settings panel: a form, a stepper a setting.

use super::*;
use crate::ui::{Block, Cell, widgets};

/// The settings panel: a stepper a setting, the debug switch and the way
/// to the key list.
pub(crate) fn settings_page(feel: &feel::Feel, debug: bool) -> Page {
    let on = if debug { "on" } else { "off" };
    Page {
        blocks: widgets::frame(
            "Settings (F11)",
            vec![
                widgets::stepper(
                    &format!("Zoom step: {}%", feel.zoom_step),
                    Action::PrevZoomStep,
                    Action::NextZoomStep,
                ),
                widgets::stepper(
                    &format!("Trackpad: {} px a notch", feel.trackpad_pixels),
                    Action::PrevTrackpad,
                    Action::NextTrackpad,
                ),
                widgets::stepper(
                    &format!("UI size: {}%", feel.ui_scale),
                    Action::PrevUiScale,
                    Action::NextUiScale,
                ),
                Block::Line(vec![widgets::toggle(
                    &format!("Debug: {on}"),
                    debug,
                    Action::ToggleDebug,
                )]),
                Block::Line(vec![Cell::new(
                    Some(Action::NextNameTags),
                    format!("Name tags: {}", crate::ui::map::NameTags::of(feel).name()),
                )]),
                Block::Line(vec![widgets::toggle(
                    &format!(
                        "Plans on other levels: {}",
                        if feel.other_plans == 1 { "On" } else { "Off" }
                    ),
                    feel.other_plans == 1,
                    Action::ToggleOtherPlans,
                )]),
                Block::Line(vec![widgets::toggle(
                    &format!("Blood: {}", if feel.blood == 1 { "On" } else { "Off" }),
                    feel.blood == 1,
                    Action::ToggleBlood,
                )]),
                Block::Line(vec![widgets::toggle(
                    &format!(
                        "Debug panel: {}",
                        if feel.debug_panel == 1 { "On" } else { "Off" }
                    ),
                    feel.debug_panel == 1,
                    Action::ToggleDebugPanel,
                )]),
                Block::Line(vec![Cell::new(Some(Action::KeysPage), "Keys")]),
            ],
        ),
    }
}

pub(crate) fn settings_rows(feel: &feel::Feel, debug: bool) -> Vec<PanelRow> {
    settings_page(feel, debug).flatten()
}
