//! Rebinding: every key in the table can be changed in the settings panel.
//! The changes are kept in one small file for the player, `keys.txt`, a line
//! a changed key: the action's name, then `=`, then the key's name.

use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use crate::{Action, Bind, KEYS, When, key_name};
use bevy::prelude::KeyCode;
use std::path::Path;

const FILE: &str = "keys.txt";

/// Keys that can be bound. Modifiers, Enter and Escape are left out: they
/// have jobs of their own.
const BINDABLE: &[KeyCode] = {
    use KeyCode::*;
    &[
        KeyA,
        KeyB,
        KeyC,
        KeyD,
        KeyE,
        KeyF,
        KeyG,
        KeyH,
        KeyI,
        KeyJ,
        KeyK,
        KeyL,
        KeyM,
        KeyN,
        KeyO,
        KeyP,
        KeyQ,
        KeyR,
        KeyS,
        KeyT,
        KeyU,
        KeyV,
        KeyW,
        KeyX,
        KeyY,
        KeyZ,
        Digit0,
        Digit1,
        Digit2,
        Digit3,
        Digit4,
        Digit5,
        Digit6,
        Digit7,
        Digit8,
        Digit9,
        F1,
        F2,
        F3,
        F4,
        F5,
        F6,
        F7,
        F8,
        F9,
        F10,
        F11,
        F12,
        ArrowUp,
        ArrowDown,
        ArrowLeft,
        ArrowRight,
        Space,
        Tab,
        Backspace,
        Backquote,
        Minus,
        Equal,
        BracketLeft,
        BracketRight,
        Semicolon,
        Quote,
        Comma,
        Period,
        Slash,
        Backslash,
        PageUp,
        PageDown,
        Home,
        End,
        Insert,
        Delete,
        NumpadAdd,
        NumpadSubtract,
        NumpadMultiply,
        NumpadDivide,
        Numpad0,
        Numpad1,
        Numpad2,
        Numpad3,
        Numpad4,
        Numpad5,
        Numpad6,
        Numpad7,
        Numpad8,
        Numpad9,
    ]
};

fn code_from_name(name: &str) -> Option<KeyCode> {
    BINDABLE.iter().copied().find(|k| format!("{k:?}") == name)
}

fn action_name(action: Action) -> String {
    format!("{action:?}")
}

/// The live key of an action; the default's if the table lacks it.
pub fn key_of(binds: &[Bind], action: Action) -> KeyCode {
    let found = binds.iter().find(|b| b.2 == action);
    found
        .or_else(|| KEYS.iter().find(|b| b.2 == action))
        .map_or(KeyCode::Escape, |b| b.1)
}

/// The changed keys as file text.
fn to_text(binds: &[Bind]) -> String {
    let mut out = String::new();
    for (now, default) in binds.iter().zip(KEYS.iter()) {
        if now.1 != default.1 {
            out.push_str(&format!("{} = {:?}\n", action_name(now.2), now.1));
        }
    }
    out
}

/// Puts the keys a file names on `binds`; lines it does not know are ignored.
fn apply_text(binds: &mut [Bind], text: &str) {
    for line in text.lines() {
        let Some((name, key)) = line.split_once('=') else {
            continue;
        };
        let Some(key) = code_from_name(key.trim()) else {
            continue;
        };
        if let Some(bind) = binds.iter_mut().find(|b| action_name(b.2) == name.trim()) {
            bind.1 = key;
        }
    }
}

/// The table as the player left it: the defaults under the saved keys.
pub fn load(dir: &Path) -> Vec<Bind> {
    let mut binds = KEYS.to_vec();
    if let Ok(text) = std::fs::read_to_string(dir.join(FILE)) {
        apply_text(&mut binds, &text);
    }
    binds
}

pub fn save(dir: &Path, binds: &[Bind]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(FILE), to_text(binds))
}

/// Gives row `row` the pressed key. False when the key cannot be bound, so
/// the row keeps waiting. Escape is never bound: it stops the waiting.
pub fn rebind(binds: &mut [Bind], row: usize, key: KeyCode) -> bool {
    if key == KeyCode::Escape {
        return true;
    }
    if !BINDABLE.contains(&key) {
        return false;
    }
    if let Some(bind) = binds.get_mut(row) {
        bind.1 = key;
    }
    true
}

/// Pairs of rows that share a key while both are live together.
fn clashes(binds: &[Bind]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, a) in binds.iter().enumerate() {
        for (j, b) in binds.iter().enumerate().skip(i + 1) {
            if a.0 == b.0 && a.1 == b.1 {
                out.push((i, j));
            }
        }
    }
    out
}

/// A Dwarf Fortress style set: stockpiles on P, build on B, zones on Z, with
/// the keys they took going to the tools that had them.
pub fn dfish(binds: &mut [Bind]) {
    use crate::{Field, Tool, ZoneKind};
    let swaps = [
        (
            Action::Tool(Tool::Stockpile(true)),
            Action::Tool(Tool::Prioritize),
        ),
        (
            Action::Tool(Tool::Build(crate::BED)),
            Action::ToggleBlueprint,
        ),
        (
            Action::Tool(Tool::Zone(Some(ZoneKind::Bedroom))),
            Action::Edit(Field::Zoom),
        ),
    ];
    for (a, b) in swaps {
        let (Some(i), Some(j)) = (
            binds.iter().position(|x| x.2 == a),
            binds.iter().position(|x| x.2 == b),
        ) else {
            continue;
        };
        let key = binds[i].1;
        binds[i].1 = binds[j].1;
        binds[j].1 = key;
    }
}

/// What a row says of its key.
fn key_label(bind: &Bind) -> String {
    match bind.0 {
        When::Always => key_name(bind.1),
        When::Shift => format!("Shift {}", key_name(bind.1)),
        When::Ctrl => format!("Ctrl {}", key_name(bind.1)),
        When::Stamping => format!("{} with stamps", key_name(bind.1)),
    }
}

/// The start of a help line, short enough for a row.
fn short(what: &str) -> &str {
    what.split([':', ',', '(']).next().unwrap_or(what).trim()
}

/// The key list: Reset and the preset, the clashes, then a table a key.
/// A click on a row waits for the next key; it reads as the one old line.
pub fn page(binds: &[Bind], waiting: Option<usize>) -> Page {
    let clashing = clashes(binds);
    let mut blocks = widgets::frame(
        "Keys",
        vec![Block::Buttons(vec![
            widgets::button("Reset", Action::KeysReset),
            widgets::button("DF-ish", Action::KeysDfish),
        ])],
    );
    for &(i, j) in &clashing {
        blocks.push(Block::Note(
            format!(
                "Clash: {} and {} on {}",
                short(binds[i].3),
                short(binds[j].3),
                key_label(&binds[i])
            ),
            Tone::Bad,
        ));
    }
    let rows = binds
        .iter()
        .enumerate()
        .map(|(i, bind)| {
            let key = if waiting == Some(i) {
                "press a key".to_string()
            } else {
                key_label(bind)
            };
            let clash = clashing.iter().any(|&(a, b)| a == i || b == i);
            let tone = match (waiting == Some(i), clash) {
                (true, _) => Tone::Warn,
                (_, true) => Tone::Bad,
                _ => Tone::Normal,
            };
            let mark = if clash { " (clash)" } else { "" };
            Row {
                action: Some(Action::Rebind(i)),
                cells: vec![
                    Cell::text(short(bind.3)).tone(tone),
                    Cell::text(format!("{key}{mark}")).tone(tone),
                ],
                flat: Some((
                    Some(Action::Rebind(i)),
                    format!("{}: {key}{mark}", short(bind.3)),
                )),
            }
        })
        .collect();
    blocks.push(widgets::table(&[("Action", 360.0), ("Key", 200.0)], rows));
    Page { blocks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_view;
    use crate::{Action, KEYS, Tool};

    fn row_of(binds: &[Bind], action: Action) -> usize {
        binds.iter().position(|b| b.2 == action).unwrap()
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rl-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_defaults_have_no_clash_and_unique_action_names() {
        assert!(clashes(&KEYS).is_empty());
        let mut names: Vec<String> = KEYS.iter().map(|b| action_name(b.2)).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "two rows share an action name");
    }

    #[test]
    fn only_changed_keys_are_written_and_they_load_back() {
        let dir = scratch("roundtrip");
        let mut binds = KEYS.to_vec();
        assert_eq!(to_text(&binds), "");
        let i = row_of(&binds, Action::Undo);
        assert!(rebind(&mut binds, i, KeyCode::KeyU));
        let text = to_text(&binds);
        assert_eq!(text.lines().count(), 1, "{text}");
        save(&dir, &binds).unwrap();
        let back = load(&dir);
        assert_eq!(key_of(&back, Action::Undo), KeyCode::KeyU);
        assert!(back.iter().zip(&binds).all(|(a, b)| a.1 == b.1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_with_junk_lines_changes_only_what_it_names() {
        let mut binds = KEYS.to_vec();
        let text =
            "no equals here\nNotAnAction = KeyU\nUndo = NotAKey\nUndo = Enter\n= =\nUndo = KeyU\n";
        apply_text(&mut binds, text);
        assert_eq!(key_of(&binds, Action::Undo), KeyCode::KeyU);
        let changed = binds
            .iter()
            .zip(KEYS.iter())
            .filter(|(a, b)| a.1 != b.1)
            .count();
        assert_eq!(changed, 1);
        let dir = scratch("missing");
        assert!(load(&dir).iter().zip(KEYS.iter()).all(|(a, b)| a.1 == b.1));
    }

    #[test]
    fn escape_stops_the_wait_and_modifiers_and_enter_keep_it() {
        let mut binds = KEYS.to_vec();
        let i = row_of(&binds, Action::Undo);
        let old = binds[i].1;
        assert!(rebind(&mut binds, i, KeyCode::Escape), "Esc ends the wait");
        assert_eq!(binds[i].1, old, "and binds nothing");
        for k in [KeyCode::ShiftLeft, KeyCode::ControlLeft, KeyCode::Enter] {
            assert!(!rebind(&mut binds, i, k), "{k:?} keeps waiting");
            assert_eq!(binds[i].1, old);
        }
        assert!(rebind(&mut binds, i, KeyCode::F9));
        assert_eq!(binds[i].1, KeyCode::F9);
    }

    #[test]
    fn a_shared_key_clashes_only_when_both_rows_are_live_together() {
        let mut binds = KEYS.to_vec();
        let a = row_of(&binds, Action::Undo);
        assert_eq!(binds[a].0, When::Ctrl);
        let other = binds.iter().position(|b| b.0 == When::Always).unwrap();
        binds[a].1 = binds[other].1;
        assert!(clashes(&binds).is_empty(), "different When do not clash");
        let (i, j) = (
            binds.iter().position(|b| b.0 == When::Always).unwrap(),
            binds.iter().rposition(|b| b.0 == When::Always).unwrap(),
        );
        binds[j].1 = binds[i].1;
        assert!(clashes(&binds).contains(&(i, j)));
        let page = page(&binds, None).flatten();
        let all: Vec<&str> = page.iter().flatten().map(|c| c.1.as_str()).collect();
        assert!(all.iter().any(|t| t.starts_with("Clash:")), "{all:?}");
        assert!(all.iter().any(|t| t.contains("(clash)")));
    }

    #[test]
    fn the_df_preset_swaps_three_pairs_without_a_clash_and_reset_undoes_it() {
        let mut binds = KEYS.to_vec();
        let p = row_of(&binds, Action::Tool(Tool::Stockpile(true)));
        let was_p = binds[p].1;
        dfish(&mut binds);
        assert!(clashes(&binds).is_empty());
        assert_ne!(binds[p].1, was_p);
        let swapped = binds
            .iter()
            .zip(KEYS.iter())
            .filter(|(a, b)| a.1 != b.1)
            .count();
        assert_eq!(swapped, 6);
        let mut view = test_view();
        view.act(Action::KeysDfish);
        assert_eq!(view.binds[p].1, binds[p].1);
        view.act(Action::Rebind(3));
        assert_eq!(view.rebinding, Some(3));
        view.act(Action::Rebind(3));
        assert_eq!(view.rebinding, None, "a second click stops waiting");
        view.act(Action::Rebind(4));
        view.act(Action::KeysReset);
        assert_eq!(view.rebinding, None);
        assert!(view.binds.iter().zip(KEYS.iter()).all(|(a, b)| a.1 == b.1));
    }

    #[test]
    fn a_rebound_key_moves_the_label_and_the_old_key_is_free() {
        let mut binds = KEYS.to_vec();
        let i = row_of(&binds, Action::Undo);
        let old = binds[i].1;
        rebind(&mut binds, i, KeyCode::F10);
        assert_eq!(key_of(&binds, Action::Undo), KeyCode::F10);
        assert!(
            binds
                .iter()
                .all(|b| b.2 == Action::Undo || b.1 != KeyCode::F10 || b.0 != binds[i].0)
        );
        assert_eq!(
            key_label(&binds[i]),
            format!("Ctrl {}", key_name(KeyCode::F10))
        );
        assert_ne!(old, KeyCode::F10);
    }
}
