//! The key table and the help text built from it.

use super::*;

/// One row of [`KEYS`]: when it is live, its key, what it does and its help.
pub(crate) type Bind = (When, KeyCode, Action, &'static str);

/// When a key in [`KEYS`] is live.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum When {
    Stamping,
    Shift,
    /// Control, or Command on a Mac.
    Ctrl,
    Always,
}

/// Every key bound to an action. The first live match wins, so stamp keys
/// come first, then Shift keys, then plain ones.
pub(crate) const KEYS: [Bind; 80] = [
    (
        When::Stamping,
        KeyCode::KeyR,
        Action::RotateStamp,
        "Rotate the stamp",
    ),
    (
        When::Stamping,
        KeyCode::KeyF,
        Action::MirrorStamp,
        "Mirror the stamp",
    ),
    (
        When::Shift,
        KeyCode::Equal,
        Action::MoreOrders,
        "One more order at the workshop under the pointer",
    ),
    (
        When::Shift,
        KeyCode::Minus,
        Action::FewerOrders,
        "One fewer order at the workshop",
    ),
    (
        When::Shift,
        KeyCode::BracketRight,
        Action::MoreKept,
        "Keep 5 more of the workshop's product",
    ),
    (
        When::Shift,
        KeyCode::BracketLeft,
        Action::FewerKept,
        "Keep 5 fewer",
    ),
    (
        When::Shift,
        KeyCode::KeyR,
        Action::NextRecipe,
        "Next recipe at the workshop",
    ),
    (
        When::Shift,
        KeyCode::KeyJ,
        Action::ToggleAllowed,
        "Let the selected citizen work at the workshop, or not",
    ),
    (
        When::Shift,
        KeyCode::KeyK,
        Action::Link(Link::TakeFrom),
        "Pick a workshop, then a stockpile it takes input from",
    ),
    (
        When::Shift,
        KeyCode::KeyL,
        Action::Link(Link::GiveTo),
        "Pick a workshop, then a stockpile its products go to",
    ),
    (
        When::Shift,
        KeyCode::KeyX,
        Action::Tool(Tool::Fell(true)),
        "Fell trees (again to unmark)",
    ),
    (
        When::Shift,
        KeyCode::KeyF,
        Action::Tool(Tool::Farm(true)),
        "Farm plots (again to clear)",
    ),
    (
        When::Shift,
        KeyCode::KeyT,
        Action::Tool(Tool::Animals(Some(AnimalOrder::Tame))),
        "Animals: tame, slaughter tame ones, clear orders",
    ),
    (
        When::Ctrl,
        KeyCode::KeyZ,
        Action::Undo,
        "Undo the last marks or plans, until work starts",
    ),
    (
        When::Always,
        KeyCode::F1,
        Action::ToggleHelp,
        "Show or hide this help",
    ),
    (
        When::Always,
        KeyCode::F2,
        Action::Panel(Panel::Citizens),
        "Show or hide the citizen list",
    ),
    (
        When::Always,
        KeyCode::F3,
        Action::Panel(Panel::Stock),
        "Show or hide the stock",
    ),
    (
        When::Always,
        KeyCode::F4,
        Action::Panel(Panel::World),
        "Show or hide the world: towns and how far they are",
    ),
    (
        When::Always,
        KeyCode::F6,
        Action::Panel(Panel::Work),
        "Show or hide the work grid: each citizen's labor priorities",
    ),
    (
        When::Always,
        KeyCode::F7,
        Action::Panel(Panel::Burrows),
        "Show or hide the burrows: areas citizens are held to",
    ),
    (
        When::Always,
        KeyCode::Digit7,
        Action::Panel(Panel::Squads),
        "Show or hide the squads: members, loadout, schedule and orders",
    ),
    (
        When::Always,
        KeyCode::Digit9,
        Action::Panel(Panel::Roles),
        "Show or hide the roles: work priorities, and actions on a set of citizens",
    ),
    (
        When::Always,
        KeyCode::Digit8,
        Action::Panel(Panel::Missions),
        "Show or hide the missions: send a squad to a town",
    ),
    (
        When::Always,
        KeyCode::Digit4,
        Action::Panel(Panel::Posts),
        "Show or hide the posts: leader, manager and the rest",
    ),
    (
        When::Always,
        KeyCode::Digit6,
        Action::Panel(Panel::Justice),
        "Show or hide justice: crimes, culprits and what to do with them",
    ),
    (
        When::Always,
        KeyCode::Digit5,
        Action::Panel(Panel::Trade),
        "Show or hide the trade: the caravan at the depot and your offer",
    ),
    (
        When::Always,
        KeyCode::F8,
        Action::Panel(Panel::History),
        "Show or hide the history of the world: who ruled, who moved",
    ),
    (
        When::Always,
        KeyCode::F10,
        Action::Panel(Panel::News),
        "Show or hide the news: every alert with its date, filters, and which news pauses the game",
    ),
    (
        When::Always,
        KeyCode::F11,
        Action::Panel(Panel::Settings),
        "Show or hide the settings: zoom step and trackpad speed",
    ),
    (
        When::Always,
        KeyCode::Digit0,
        Action::Panel(Panel::Needs),
        "Show or hide the needs: beds, food, workshops, stores and machines against what is wanted",
    ),
    (
        When::Always,
        KeyCode::Semicolon,
        Action::Panel(Panel::Housing),
        "Show or hide the housing: rules in order, moves they would make, who is held out",
    ),
    (
        When::Always,
        KeyCode::Quote,
        Action::Panel(Panel::AutoFort),
        "Show or hide the auto fort: presets, part levels, pending changes and the log",
    ),
    (
        When::Always,
        KeyCode::F12,
        Action::ToggleDebug,
        "Show or hide debug details: tile, ticks and ids",
    ),
    (When::Always, KeyCode::F5, Action::QuickSave, "Quicksave"),
    (
        When::Always,
        KeyCode::F9,
        Action::QuickLoad,
        "Load the quicksave",
    ),
    (
        When::Always,
        KeyCode::Escape,
        Action::Back,
        "Back: drop a drag, close the menu, help, the panel or tools, then Select; at Select it opens the menu",
    ),
    (
        When::Always,
        KeyCode::KeyM,
        Action::Tool(Tool::Dig(DigKind::Floor)),
        "Mine",
    ),
    (
        When::Always,
        KeyCode::KeyU,
        Action::Pick(Tool::Build(Piece::Stair)),
        "Stairwell: dig or build stairs up and down",
    ),
    (
        When::Always,
        KeyCode::KeyH,
        Action::Tool(Tool::Dig(DigKind::Channel)),
        "Dig a channel",
    ),
    (
        When::Always,
        KeyCode::KeyR,
        Action::Tool(Tool::Dig(DigKind::Ramp)),
        "Dig a ramp",
    ),
    (
        When::Always,
        KeyCode::KeyE,
        Action::Tool(Tool::Dig(DigKind::Remove)),
        "Remove stairs and ramps",
    ),
    (
        When::Always,
        KeyCode::KeyX,
        Action::Tool(Tool::Cancel),
        "Cancel designations and plans",
    ),
    (
        When::Always,
        KeyCode::KeyP,
        Action::Tool(Tool::Prioritize),
        "Set the priority of existing designations",
    ),
    (
        When::Always,
        KeyCode::KeyV,
        Action::Tool(Tool::Activate),
        "Activate plans",
    ),
    (
        When::Always,
        KeyCode::KeyK,
        Action::Tool(Tool::Stockpile(true)),
        "Mark stockpile tiles",
    ),
    (
        When::Always,
        KeyCode::KeyL,
        Action::Tool(Tool::Stockpile(false)),
        "Clear stockpile tiles",
    ),
    (
        When::Always,
        KeyCode::KeyY,
        Action::Tool(Tool::Stamp),
        "Stamp tool: click to place, drag to repeat",
    ),
    (
        When::Always,
        KeyCode::BracketRight,
        Action::NextStamp,
        "Next stamp",
    ),
    (
        When::Always,
        KeyCode::KeyC,
        Action::Tool(Tool::Capture),
        "Capture a box as a new stamp",
    ),
    (
        When::Always,
        KeyCode::KeyQ,
        Action::Tool(Tool::Build(BED)),
        "Build: again for the next piece",
    ),
    (
        When::Always,
        KeyCode::KeyI,
        Action::Tool(Tool::Zone(Some(ZoneKind::Bedroom))),
        "Zones: bedroom, dormitory, hospital, pasture, temple, tavern, clear",
    ),
    (
        When::Always,
        KeyCode::KeyJ,
        Action::AssignRoom,
        "Give the bedroom to the selected citizen, or free it",
    ),
    (
        When::Always,
        KeyCode::Minus,
        Action::PriorityDown,
        "Priority for new designations: sooner",
    ),
    (
        When::Always,
        KeyCode::Equal,
        Action::PriorityUp,
        "Priority for new designations: later",
    ),
    (
        When::Always,
        KeyCode::KeyO,
        Action::CycleSelect,
        "Select all tiles, ore only, or follow a vein",
    ),
    (
        When::Always,
        KeyCode::KeyB,
        Action::ToggleBlueprint,
        "Plan only: new designations wait to be activated",
    ),
    (
        When::Always,
        KeyCode::KeyT,
        Action::ToggleBrush,
        "Shape: box or paint",
    ),
    (
        When::Always,
        KeyCode::KeyG,
        Action::Edit(Field::Level),
        "Type a level",
    ),
    (
        When::Always,
        KeyCode::KeyZ,
        Action::Edit(Field::Zoom),
        "Type a zoom percent",
    ),
    (
        When::Always,
        KeyCode::Backquote,
        Action::Toggle25d,
        "Show or hide the two levels below",
    ),
    (
        When::Always,
        KeyCode::Backslash,
        Action::CycleOverlay,
        "Show the next map overlay",
    ),
    (When::Always, KeyCode::Space, Action::TogglePause, "Pause"),
    (When::Always, KeyCode::Digit1, Action::Speed(0), "Speed 1"),
    (When::Always, KeyCode::Digit2, Action::Speed(1), "Speed 2"),
    (When::Always, KeyCode::Digit3, Action::Speed(2), "Speed 3"),
    (When::Always, KeyCode::KeyW, Action::Pan(Way::Up), "Pan up"),
    (
        When::Always,
        KeyCode::KeyS,
        Action::Pan(Way::Down),
        "Pan down",
    ),
    (
        When::Always,
        KeyCode::KeyA,
        Action::Pan(Way::Left),
        "Pan left",
    ),
    (
        When::Always,
        KeyCode::KeyD,
        Action::Pan(Way::Right),
        "Pan right",
    ),
    (
        When::Always,
        KeyCode::ArrowUp,
        Action::PanAlt(Way::Up),
        "Pan up",
    ),
    (
        When::Always,
        KeyCode::ArrowDown,
        Action::PanAlt(Way::Down),
        "Pan down",
    ),
    (
        When::Always,
        KeyCode::ArrowLeft,
        Action::PanAlt(Way::Left),
        "Pan left",
    ),
    (
        When::Always,
        KeyCode::ArrowRight,
        Action::PanAlt(Way::Right),
        "Pan right",
    ),
    (
        When::Always,
        KeyCode::NumpadAdd,
        Action::ZoomKeyIn,
        "Zoom in toward the pointer",
    ),
    (
        When::Always,
        KeyCode::NumpadSubtract,
        Action::ZoomKeyOut,
        "Zoom out from the pointer",
    ),
    (
        When::Always,
        KeyCode::PageUp,
        Action::LevelKey(Way::Up),
        "Level up",
    ),
    (
        When::Always,
        KeyCode::PageDown,
        Action::LevelKey(Way::Down),
        "Level down",
    ),
    (
        When::Always,
        KeyCode::Period,
        Action::LevelKeyAlt(Way::Up),
        "Level up, second key",
    ),
    (
        When::Always,
        KeyCode::Comma,
        Action::LevelKeyAlt(Way::Down),
        "Level down, second key",
    ),
    (
        When::Always,
        KeyCode::KeyN,
        Action::SpawnCitizen,
        "Spawn a citizen under the pointer (debug)",
    ),
];

/// Mouse controls, which the key list cannot rebind.
pub(crate) const OTHER_KEYS: [(&str, &str); 5] = [
    ("Middle drag", "Pan"),
    ("Wheel", "Zoom toward the pointer"),
    ("Shift wheel", "Level up or down"),
    ("Left drag", "Use the current tool"),
    ("Right click", "Cancel the drag, or back to Select"),
];

pub(crate) fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    let name = name.strip_prefix("Key").unwrap_or(&name);
    match name {
        "Equal" => "=".into(),
        "Quote" => "'".into(),
        "Minus" => "-".into(),
        "BracketRight" => "]".into(),
        "BracketLeft" => "[".into(),
        "Escape" => "Esc".into(),
        "Period" => ".".into(),
        "Comma" => ",".into(),
        _ => name.strip_prefix("Digit").unwrap_or(name).into(),
    }
}

/// The help overlay's text, built from the bindings themselves.
pub(crate) fn help_text(binds: &[Bind]) -> String {
    let mut out = String::from("Keys (F1)\n");
    for (when, title) in [
        (When::Always, "\nTools and options"),
        (When::Shift, "\nWith Shift held"),
        (When::Ctrl, "\nWith Ctrl held"),
        (When::Stamping, "\nWith the stamp tool"),
    ] {
        out.push_str(title);
        out.push('\n');
        for &(_, key, _, what) in binds.iter().filter(|k| k.0 == when) {
            out.push_str(&format!("  {:<6} {what}\n", key_name(key)));
        }
    }
    out.push_str("\nMouse\n");
    for (key, what) in OTHER_KEYS {
        out.push_str(&format!("  {key:<28} {what}\n"));
    }
    out
}
