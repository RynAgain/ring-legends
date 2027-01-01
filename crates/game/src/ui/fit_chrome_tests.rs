//! The bars, the trays, the hover box and the menu screens fit the window
//! at every window and UI size: across for all of them, and down for the
//! ones that do not scroll. The width and height come from the model in
//! `fit`, fed by the same tables the spawn code reads.

use super::fit::{BUTTON_H, BUTTON_SIDES, flow, pack, px_width, stack, text_height, text_lines};
use super::fit_tests::{colony, layouts};
use super::screen;
use super::shell::Hub;
use crate::tests::test_view;
use crate::*;

/// Pixels a button's words are given either side of them.
const BUTTON_PAD: f32 = BUTTON_SIDES;
/// The most of the window height the top bar and the dock may take
/// together, so the map and the hub keep the rest.
const BARS_SHARE: f32 = 0.9;
/// The most the top bar takes of the window height.
const TOP_SHARE: f32 = 0.3;

fn widths(buttons: &[(Action, &str)]) -> Vec<f32> {
    buttons.iter().map(|&(a, l)| button_width(a, l)).collect()
}

fn row_width(widths: &[f32], gap: f32) -> f32 {
    widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32
}

fn words_width(words: &str) -> f32 {
    px_width(words, 14.0) + BUTTON_PAD
}

struct Fails(Vec<String>);

impl Fails {
    fn across(&mut self, what: &str, at: &str, need: f32, room: f32) {
        if need > room + 0.01 {
            self.0
                .push(format!("{what} @ {at}: needs {need:.0} of {room:.0}"));
        }
    }

    fn down(&mut self, what: &str, at: &str, need: f32, room: f32) {
        if need > room + 0.01 {
            self.0
                .push(format!("{what} @ {at}: {need:.0} tall of {room:.0}"));
        }
    }

    /// Every button's static words fit the width it is given.
    fn words(&mut self, what: &str, buttons: &[(Action, &str)]) {
        for &(action, label) in buttons.iter().filter(|b| !b.1.is_empty()) {
            self.across(
                &format!("{what} button '{label}'"),
                "any size",
                words_width(label),
                button_width(action, label),
            );
        }
    }

    fn finish(mut self) {
        self.0.sort();
        self.0.dedup();
        assert!(
            self.0.is_empty(),
            "{} overflow:\n{}",
            self.0.len(),
            self.0.join("\n")
        );
    }
}

/// How tall the top bar is, and whether each part fits across.
fn top_bar(sim: &Sim, win: Vec2, at: &str, fails: &mut Fails) -> f32 {
    let room = win.x - 24.0;
    let status = hud::status_line(sim);
    let status_lines = text_lines(&status, 15.0, room);
    let chips: Vec<(Action, &str)> = Chip::ALL.map(|c| (Action::Chip(c), "")).to_vec();
    let clock = widths(&CLOCK_BUTTONS);
    let fields = widths(&FIELD_BUTTONS);
    let chip_w = widths(&chips);
    let meter = widths(&[(Action::WealthMeter, "")]);
    for (name, row, gap) in [
        ("chips", &chip_w, 4.0),
        ("meter", &meter, 0.0),
        ("clock", &clock, 4.0),
        ("fields", &fields, 6.0),
    ] {
        fails.across(&format!("top bar {name}"), at, row_width(row, gap), room);
    }
    for chip in Chip::ALL {
        let words = hud::chip_text(sim, chip);
        fails.across(
            &format!("top bar chip '{words}'"),
            at,
            words_width(&words),
            button_width(Action::Chip(chip), ""),
        );
    }
    let meter_words = hud::wealth_meter(&sim.world);
    fails.across(
        "top bar wealth meter",
        at,
        words_width(&meter_words),
        meter[0],
    );
    let date = hud::date_label(&sim.world);
    let items = [
        (px_width(&date, 22.0).min(room), 30.0),
        (
            px_width(&status, 15.0).min(room),
            text_height(status_lines, 15.0),
        ),
        (row_width(&chip_w, 4.0), BUTTON_H),
        (meter[0], BUTTON_H),
        (row_width(&clock, 4.0), BUTTON_H),
        (row_width(&fields, 6.0), BUTTON_H),
    ];
    10.0 + pack(&items, 12.0, 4.0, room).0
}

#[test]
fn the_top_bar_fits_across_and_leaves_the_window_its_share() {
    let mut fails = Fails(Vec::new());
    let mut sim = colony(30);
    sim.colony = "The Extraordinarily Long Named Colony Of Many Words".to_string();
    for (at, layout) in layouts() {
        let win = layout.window;
        let h = top_bar(&sim, win, &at, &mut fails);
        fails.down("top bar", &at, h, win.y * TOP_SHARE);
    }
    fails.finish();
}

/// A view that makes every changing label as long as it can be.
fn wordy_view() -> View {
    let mut view = test_view();
    view.build_find = "x".repeat(40);
    view.priority = Priority::default();
    view.well_up = 99;
    view.well_down = 99;
    view.z = -99;
    view.fix = Some(planner::FixPreview {
        label: "Dig a long corridor to the farthest storeroom and back".repeat(2),
        commands: Vec::new(),
        rooms: Vec::new(),
        digs: Vec::new(),
        farms: Vec::new(),
    });
    view
}

/// What a button says now, as the game draws it.
fn drawn_words(sim: &Sim, view: &View, action: Action, label: &str) -> String {
    systems::bar_label(sim, view, action).unwrap_or_else(|| label.to_string())
}

#[test]
fn every_changing_label_fits_its_button_in_its_longest_state() {
    let mut fails = Fails(Vec::new());
    let sim = colony(30);
    let mut seen = 0;
    for view in [test_view(), wordy_view()] {
        let mut every: Vec<(Action, &str)> = Vec::new();
        every.extend(CLOCK_BUTTONS);
        every.extend(FIELD_BUTTONS);
        every.extend(tool_buttons());
        every.extend(menu_buttons());
        every.extend(TRAY_OPTIONS);
        every.extend(build_strip());
        every.push((Action::WealthMeter, ""));
        every.push((Action::FixAccept, ""));
        for &(action, label) in &every {
            let words = drawn_words(&sim, &view, action, label);
            seen += 1;
            fails.across(
                &format!("button '{words}'"),
                "any size",
                words_width(&words),
                button_width(action, label),
            );
        }
    }
    assert!(seen > 80, "walked {seen} buttons");
    fails.finish();
}

/// The words of every button the bars hold have the room their widths give.
#[test]
fn every_bar_button_has_room_for_its_words() {
    let mut fails = Fails(Vec::new());
    fails.words("clock", &CLOCK_BUTTONS);
    fails.words("fields", &FIELD_BUTTONS);
    fails.words("tools", &tool_buttons());
    fails.words("overlays", &overlay_buttons());
    fails.words("hubs", &hub_buttons());
    fails.words("menu", &menu_buttons());
    for hub in Hub::ALL {
        fails.words("tabs", &tab_buttons(hub));
    }
    fails.words("build strip", &build_strip());
    let mut every = Vec::new();
    for group in tray_groups() {
        every.extend(group.buttons);
    }
    fails.words("tray", &every);
    fails.words("tray options", &TRAY_OPTIONS);
    fails.finish();
}

/// The tray with `view`'s category open: its height and the room across it.
fn tray(sim: &Sim, view: &View, win: Vec2) -> (f32, f32, f32) {
    let room = win.x * 0.98 - 8.0 - 16.0;
    let shown = |buttons: &[(Action, &str)]| -> Vec<f32> {
        buttons
            .iter()
            .filter(|b| view.shown(&sim.world, b.0))
            .map(|&(a, l)| button_width(a, l))
            .collect()
    };
    let mut items: Vec<(f32, f32)> = Vec::new();
    let mut widest: f32 = 0.0;
    let strip = shown(&build_strip());
    if !strip.is_empty() {
        let f = flow(&strip, 6.0, room);
        widest = widest.max(f.widest);
        items.push((room, stack(f.rows, BUTTON_H, 6.0)));
    }
    for group in tray_groups() {
        let w = shown(&group.buttons);
        if w.is_empty() {
            continue;
        }
        let head = if group.lone { 0.0 } else { 12.0 * 1.3 + 3.0 };
        let natural = row_width(&w, 6.0);
        let across = natural.min(room);
        let f = flow(&w, 6.0, across);
        widest = widest.max(f.widest);
        items.push((across, head + stack(f.rows, BUTTON_H, 6.0)));
    }
    let groups = pack(&items, 18.0, 8.0, room)
        .0
        .min(win.y * TRAY_HEIGHT / 100.0);
    let options = shown(&TRAY_OPTIONS);
    let f = flow(&options, 6.0, room);
    widest = widest.max(f.widest);
    let line = stack(f.rows, BUTTON_H, 6.0);
    let gap = if line > 0.0 && groups > 0.0 { 6.0 } else { 0.0 };
    (16.0 + groups + gap + line, widest, room)
}

/// A view with `category` open and `tool` picked, the way a player has it.
fn open_tray(category: Category, tool: Tool, group: Option<BuildGroup>) -> View {
    let mut view = test_view();
    view.category = Some(category);
    view.tool = tool;
    view.build_group = group;
    view.more_shops = true;
    view
}

/// Every tray state: each category with each of its tools picked, and the
/// Build tray under All and under each of its groups.
fn tray_states() -> Vec<(String, View)> {
    let mut states = Vec::new();
    for &(category, name, tools) in CATEGORIES.iter() {
        let groups: Vec<Option<BuildGroup>> = if category == Category::Build {
            std::iter::once(None)
                .chain(BuildGroup::ALL.map(Some))
                .collect()
        } else {
            vec![None]
        };
        for group in groups {
            let picked = std::iter::once(Tool::Select).chain(tools.iter().map(|t| t.0));
            for tool in picked {
                let tag = group.map_or("all", BuildGroup::name);
                states.push((
                    format!("{name} tray ({tag}, {tool:?})"),
                    open_tray(category, tool, group),
                ));
            }
        }
    }
    states
}

fn dock(sim: &Sim, tray_h: f32, win: Vec2, at: &str, fails: &mut Fails) -> f32 {
    let room = win.x - 16.0;
    let mut items = Vec::new();
    for (name, buttons) in [
        ("tools", tool_buttons()),
        ("hubs", hub_buttons()),
        ("overlays", overlay_buttons()),
    ] {
        let w = widths(&buttons);
        let across = row_width(&w, 6.0).min(room);
        let f = flow(&w, 6.0, across);
        fails.across(&format!("dock {name}"), at, f.widest, room);
        items.push((across, stack(f.rows, BUTTON_H, 6.0)));
    }
    let bar = 12.0 + pack(&items, 12.0, 6.0, room).0;
    let _ = sim;
    bar + if tray_h > 0.0 { 6.0 + tray_h } else { 0.0 }
}

#[test]
fn the_dock_and_the_tray_fit_across_and_with_the_top_bar_leave_the_map_its_share() {
    let mut fails = Fails(Vec::new());
    let sim = colony(30);
    let mut seen = 0;
    for (at, layout) in layouts() {
        let win = layout.window;
        let top = top_bar(&sim, win, &at, &mut fails);
        let closed = dock(&sim, 0.0, win, &at, &mut fails);
        fails.down("top bar and dock", &at, top + closed, win.y * 0.7);
        for (name, view) in tray_states() {
            seen += 1;
            let (h, widest, room) = tray(&sim, &view, win);
            fails.across(&format!("{name} widest button"), &at, widest, room);
            let open = dock(&sim, h, win, &at, &mut fails);
            fails.down(
                &format!("top bar and dock with {name}"),
                &at,
                top + open,
                win.y * BARS_SHARE,
            );
        }
    }
    assert!(seen > 9 * 6, "walked {seen} tray states");
    fails.finish();
}

/// Text that wraps inside the hover box is as tall as its lines.
fn hover_height(texts: &[String], px: f32, room: f32) -> f32 {
    let lines: usize = texts.iter().map(|t| text_lines(t, px, room - 20.0)).sum();
    text_height(lines, px) + 12.0
}

#[test]
fn the_hover_box_fits_its_words_in_the_height_it_is_given() {
    let mut fails = Fails(Vec::new());
    let mut sim = colony(30);
    let shop = crate::tests::place_shop(&mut sim, WorkshopKind::Forge);
    let mut view = test_view();
    let mut texts = vec![hud::wealth_hover(&sim.world)];
    for at in [shop, shop.offset(40, 40, 0)] {
        view.hover = Some(at);
        texts.extend(
            ui::map::hover_lines(&sim, &view)
                .into_iter()
                .map(|l| l.text),
        );
    }
    texts.retain(|t| !t.is_empty());
    assert!(texts.len() >= 2, "the hover box drew {texts:?}");
    for (at, layout) in layouts() {
        for text in &texts {
            let h = hover_height(std::slice::from_ref(text), 14.0, layout.hover.w);
            fails.down(
                &format!("hover box '{text:.20}'"),
                &at,
                h,
                layout.hover_room(),
            );
        }
        let status = hud::status_text(&sim.world, &view);
        let h = hover_height(&[status], 14.0, layout.hover.w);
        fails.down("hover box status", &at, h, layout.hover_room());
    }
    fails.finish();
}

/// Where a menu screen's form sits in `window` physical pixels at `percent`.
fn form_width(window: Vec2, percent: f32, preview: bool) -> f32 {
    let scale = screen::fit_scale(window, percent / 100.0);
    screen::regions(window / scale, preview).form.w
}

/// How wide a menu screen's picture is at `percent`.
fn picture_width(window: Vec2, percent: f32) -> f32 {
    let scale = screen::fit_scale(window, percent / 100.0);
    screen::regions(window / scale, true)
        .preview
        .map_or(0.0, |p| p.w)
}

fn screen_windows() -> Vec<(String, Vec2, f32)> {
    let mut all = Vec::new();
    for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)] {
        for percent in [100.0, 125.0, 150.0] {
            all.push((format!("{w}x{h} at {percent}%"), Vec2::new(w, h), percent));
        }
    }
    all
}

/// The most room a button's words need, in the heading size the menu
/// screens use, with the screens' padding either side.
fn menu_button(words: &str) -> f32 {
    px_width(words, 15.0) + 24.0
}

#[test]
fn the_menu_screens_fit_their_forms_and_footers_at_every_size() {
    let mut fails = Fails(Vec::new());
    let grid = |cols: &[f32]| cols.iter().sum::<f32>() + 2.0 * ui::theme::PAD_X;
    let credits = crate::title::CREDITS
        .iter()
        .map(|l| px_width(l, 14.0))
        .fold(0.0, f32::max);
    let supplies = founding::Supply::ALL
        .iter()
        .map(|s| {
            let cost = s.cost();
            let words = format!("{} 9999 ({cost} points each)", s.name());
            px_width(&words, 14.0)
        })
        .fold(0.0, f32::max);
    let founding_body = 420.0f32.max(grid(&founding::FOUNDER_COLUMNS))
        + 40.0
        + menu_button("-")
        + menu_button("+")
        + 12.0
        + supplies;
    for (at, window, percent) in screen_windows() {
        let alone = form_width(window, percent, false);
        let beside = form_width(window, percent, true);
        for (what, need, room) in [
            (
                "title worlds table",
                grid(&crate::title::WORLD_COLUMNS),
                alone,
            ),
            (
                "title saves table",
                grid(&crate::title::SAVE_COLUMNS),
                alone,
            ),
            ("title credits", credits, alone),
            ("title list", 280.0, alone),
            ("founding body", founding_body, alone),
            (
                "new world seed row",
                300.0f32.max(menu_button("History seed 18446744073709551615"))
                    + 8.0
                    + menu_button("Random"),
                beside,
            ),
            (
                "site zoom out, in the corner of the map",
                menu_button("Zoom out") + 2.0 * 8.0,
                picture_width(window, percent),
            ),
            (
                "site and new world buttons",
                menu_button("Near a beast lair"),
                beside,
            ),
        ] {
            fails.across(what, &at, need, room);
        }
    }
    let primary = 260.0;
    let back = 160.0;
    for words in [
        "Found the colony",
        "Create world",
        "Settle here",
        "New colony here",
        "Delete",
    ] {
        fails.across(
            &format!("primary '{words}'"),
            "any size",
            px_width(words, 20.0) + 36.0,
            primary,
        );
    }
    for words in ["Back", "Cancel"] {
        fails.across(
            &format!("back '{words}'"),
            "any size",
            menu_button(words),
            back,
        );
    }
    fails.finish();
}
