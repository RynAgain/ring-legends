//! Icons and the Build tray's groups and find field.

use crate::render::icons::Icon;
use crate::tests::test_view;
use crate::tools::{BuildGroup, build_group};
use crate::ui::{Cell, Page, widgets};
use crate::*;

fn hash(icon: Icon) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    icon.rgba().hash(&mut h);
    h.finish()
}

#[test]
fn every_labor_and_need_has_a_picture_of_its_own() {
    let mut icons: Vec<Icon> = (0..LABORS.len() as u8).map(Icon::Labor).collect();
    icons.extend(Need::ALL.map(Icon::Need));
    let mut seen = Vec::new();
    for icon in icons {
        assert_eq!(icon.size(), (16, 16));
        assert!(icon.rgba().chunks(4).filter(|p| p[3] > 0).count() > 20);
        assert!(!seen.contains(&hash(icon)), "{icon:?} repeats a picture");
        seen.push(hash(icon));
    }
}

#[test]
fn a_good_draws_in_its_own_colour_at_twelve_pixels() {
    let wood = Icon::Goods(material::WOOD);
    assert_eq!(wood.size(), (12, 12));
    assert_ne!(hash(wood), hash(Icon::Goods(material::PLANKS)));
    assert_ne!(hash(wood), hash(Icon::Goods(material::GOLD)));
    assert_ne!(
        hash(Icon::Goods(material::GOLD)),
        hash(Icon::Goods(material::SYLUVEL))
    );
}

#[test]
fn an_icon_on_a_cell_or_a_column_head_does_not_change_what_a_page_reads_as() {
    let plain = Page {
        blocks: vec![widgets::table(
            &[("Min", 58.0)],
            vec![widgets::row(vec![Cell::text("3")])],
        )],
    };
    let drawn = Page {
        blocks: vec![widgets::with_icons(
            widgets::table(
                &[("Min", 58.0)],
                vec![widgets::row(vec![Cell::text("3").icon(Icon::Labor(0))])],
            ),
            &[Some(Icon::Labor(0))],
        )],
    };
    assert_eq!(plain.flatten(), drawn.flatten());
    let heads = |p: &Page| -> Vec<String> {
        p.lines()
            .iter()
            .flat_map(|l| l.cells.iter().map(|c| c.label.clone()))
            .collect()
    };
    assert_eq!(heads(&plain), heads(&drawn));
}

fn build_pieces() -> Vec<Tool> {
    CATEGORIES
        .iter()
        .filter(|c| c.0 == Category::Build)
        .flat_map(|c| c.2.iter().map(|t| t.0))
        .collect()
}

#[test]
fn every_buildable_piece_is_in_exactly_one_group() {
    let tools = build_pieces();
    for piece in PIECES {
        assert!(tools.contains(&Tool::Build(piece)), "{piece:?} not in tray");
    }
    for &tool in &tools {
        let group = build_group(tool).unwrap_or_else(|| panic!("{tool:?} has no group"));
        assert_eq!(
            BuildGroup::ALL.iter().filter(|&&g| g == group).count(),
            1,
            "{tool:?}"
        );
    }
    for group in BuildGroup::ALL
        .into_iter()
        .filter(|&g| g != BuildGroup::Rooms)
    {
        assert!(tools.iter().any(|&t| build_group(t) == Some(group)));
    }
}

fn shown_tools(view: &View, world: &World) -> Vec<Tool> {
    build_pieces()
        .into_iter()
        .filter(|&t| view.shown(world, Action::Pick(t)))
        .collect()
}

#[test]
fn a_group_click_shows_that_groups_pieces_and_all_shows_every_one_again() {
    let world = new_sim(1, AREA).world;
    let mut view = test_view();
    view.act(Action::Category(Category::Build));
    let before = shown_tools(&view, &world);
    for group in BuildGroup::ALL {
        assert!(view.shown(&world, Action::BuildGroup(Some(group))));
        view.act(Action::BuildGroup(Some(group)));
        assert!(view.active(Action::BuildGroup(Some(group))));
        let shown = shown_tools(&view, &world);
        let want: Vec<Tool> = build_pieces()
            .into_iter()
            .filter(|&t| build_group(t) == Some(group))
            .collect();
        assert_eq!(shown, want, "{group:?}");
    }
    view.act(Action::BuildGroup(None));
    assert_eq!(shown_tools(&view, &world), before);
    view.act(Action::Category(Category::Dig));
    assert!(!view.shown(&world, Action::BuildGroup(None)));
}

#[test]
fn find_narrows_the_tray_by_name_and_clear_brings_it_back() {
    let world = new_sim(1, AREA).world;
    let mut view = test_view();
    view.act(Action::Category(Category::Build));
    let before = shown_tools(&view, &world);
    assert!(!view.shown(&world, Action::ClearBuildFind));
    view.act(Action::Edit(Field::BuildFind));
    view.typed = "pump".into();
    let live = shown_tools(&view, &world);
    assert_eq!(live.len(), 2, "Pump and Screw pump");
    assert!(view.shown(&world, Action::ClearBuildFind));
    view.editing = None;
    view.build_find = "pump".into();
    assert_eq!(shown_tools(&view, &world), live);
    view.act(Action::ClearBuildFind);
    assert_eq!(shown_tools(&view, &world), before);
}

#[test]
fn a_find_reaches_a_workshop_hidden_behind_more() {
    let world = new_sim(1, AREA).world;
    let mut view = test_view();
    view.act(Action::Category(Category::Build));
    let tool = shop(WorkshopKind::Tannery);
    assert!(!view.shown(&world, Action::Pick(tool)));
    view.build_find = "tanner".into();
    assert!(view.shown(&world, Action::Pick(tool)));
    view.build_find.clear();
    view.act(Action::BuildGroup(Some(BuildGroup::Workshops)));
    assert!(view.shown(&world, Action::Pick(tool)));
}
