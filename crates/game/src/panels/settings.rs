//! The settings rows.

use super::*;

/// The settings panel: a row a setting, clicking it moves to the next value.
pub(crate) fn settings_rows(feel: &feel::Feel) -> Vec<PanelRow> {
    vec![
        vec![(None, "Settings (F11)".to_string())],
        vec![(
            Some(Action::NextZoomStep),
            format!("Zoom step: {}%", feel.zoom_step),
        )],
        vec![(
            Some(Action::NextTrackpad),
            format!("Trackpad: {} px a notch", feel.trackpad_pixels),
        )],
        vec![(
            Some(Action::NextUiScale),
            format!("UI size: {}%", feel.ui_scale),
        )],
        vec![(
            Some(Action::NextNameTags),
            format!("Name tags: {}", crate::ui::map::NameTags::of(feel).name()),
        )],
        vec![(Some(Action::KeysPage), "Keys".to_string())],
    ]
}

pub(crate) fn settings_lines(feel: &feel::Feel) -> Vec<(Option<Action>, String)> {
    settings_rows(feel)
        .into_iter()
        .map(|row| {
            (
                None,
                row.into_iter().map(|c| c.1).collect::<Vec<_>>().join(" "),
            )
        })
        .collect()
}
