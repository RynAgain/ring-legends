//! The Units panel: every unit on the map in groups, each row a click that
//! centres the camera on where the unit is now, and a Follow that keeps
//! it there as the unit moves.

use sim::{AnimalId, CitizenId, PersonId, Pos, RaiderId, World};

use crate::alerts::Kind;
use crate::panels::capital;
use crate::ui::{Block, Cell, Page, Row, Tone, widgets};
use crate::{Action, Field, View, hud};

/// Tiles from where an alert says a unit was that it still counts as that
/// unit.
const SUBJECT_RANGE: i32 = 3;

const COLUMNS: [(&str, f32); 3] = [("Name", 130.0), ("State", 170.0), ("Where", 80.0)];
/// What the columns of words are squeezed to in a narrow hub.
const WORDS_LEAST: f32 = 56.0;

/// Something that moves on the map, found again by the id it was given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Citizen(CitizenId),
    Animal(AnimalId),
    Raider(RaiderId),
    Monster(u32),
    /// A person of the guests at the tavern or of the caravan at the depot.
    Visitor(PersonId),
}

impl Unit {
    /// Where the unit is now, or nothing when it is gone.
    pub fn pos(self, world: &World) -> Option<Pos> {
        match self {
            Unit::Citizen(id) => world.citizens().get(id).map(|c| c.pos),
            Unit::Animal(id) => world.animals().get(id).map(|a| a.pos),
            Unit::Raider(id) => world.raiders().get(id).map(|r| r.pos),
            Unit::Monster(id) => world.monsters().iter().find(|m| m.id == id).map(|m| m.pos),
            Unit::Visitor(person) => {
                let stay = world.stay().filter(|s| s.party.members.contains(&person));
                if let Some(stay) = stay {
                    return Some(world.stay_spot().unwrap_or(stay.at));
                }
                world
                    .visit()
                    .filter(|v| v.party.members.contains(&person))
                    .map(|v| v.depot)
            }
        }
    }
}

/// The kinds of unit the panel groups by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Citizens,
    Animals,
    Enemies,
    Visitors,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::Citizens,
        Group::Animals,
        Group::Enemies,
        Group::Visitors,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Group::Citizens => "Citizens",
            Group::Animals => "Animals",
            Group::Enemies => "Enemies",
            Group::Visitors => "Visitors",
        }
    }
}

/// One click in the Units panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Click {
    /// Shows one group, or all of them.
    Tab(Option<Group>),
    /// Centres on the unit, selects it, and keeps the camera on it when
    /// Follow is on.
    Track(Unit),
    /// Centres on where the unit is now, or on the place given when it is
    /// gone: what an alert about a unit opens.
    Jump(Unit, Pos),
    ClearFind,
}

/// What the Units panel remembers between frames.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub tab: Option<Group>,
    pub find: String,
    /// The non-citizen the camera is on; a citizen is the selected one.
    pub tracked: Option<Unit>,
}

/// Does a click on the panel, which needs the world to know where the
/// unit is.
pub fn apply(view: &mut View, world: &World, click: Click) {
    match click {
        Click::Tab(tab) => view.units.tab = tab,
        Click::ClearFind => view.units.find.clear(),
        Click::Track(unit) => {
            let Some(at) = unit.pos(world) else {
                return;
            };
            match unit {
                Unit::Citizen(id) => view.act(Action::SelectCitizen(id)),
                other => {
                    view.selected = None;
                    view.units.tracked = Some(other);
                }
            }
            view.act(Action::Goto(at));
        }
        Click::Jump(unit, was) => view.act(Action::Goto(unit.pos(world).unwrap_or(was))),
    }
}

/// The unit an alert of this kind, said to be at `at`, is about: the one
/// of its sort standing nearest there.
pub fn subject(world: &World, kind: Kind, at: Option<Pos>) -> Option<Unit> {
    let at = at?;
    let near = |p: Pos| {
        let d = (p.x - at.x).abs().max((p.y - at.y).abs());
        (p.z == at.z && d <= SUBJECT_RANGE).then_some(d)
    };
    match kind {
        Kind::GiantSeen => world
            .animals()
            .iter()
            .filter(|(_, a)| a.species.is_giant() && !a.tame())
            .filter_map(|(id, a)| Some((near(a.pos)?, Unit::Animal(id))))
            .min_by_key(|&(d, _)| d)
            .map(|(_, unit)| unit),
        Kind::BeastComes | Kind::ForgottenBeast => world
            .monsters()
            .iter()
            .filter_map(|m| Some((near(m.pos)?, Unit::Monster(m.id))))
            .min_by_key(|&(d, _)| d)
            .map(|(_, unit)| unit),
        Kind::RaidersOnMap | Kind::Ambush | Kind::ThiefSeen | Kind::ChildTaken => world
            .raiders()
            .iter()
            .filter_map(|(id, r)| Some((near(r.pos)?, Unit::Raider(id))))
            .min_by_key(|&(d, _)| d)
            .map(|(_, unit)| unit),
        _ => None,
    }
}

/// One unit as the panel lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub unit: Unit,
    pub group: Group,
    pub name: String,
    pub state: String,
    pub at: Pos,
}

fn animal_state(world: &World, a: &sim::Animal) -> String {
    let act = if a.fleeing && !a.fights() {
        "fleeing"
    } else if a.fights() {
        "hostile"
    } else if a.lured() {
        "being tamed"
    } else if a.hunter.is_some() {
        "hunted"
    } else if a.wounds > 0 {
        "wounded"
    } else if a.rest > 0 {
        "resting"
    } else if a.tame() {
        "grazing"
    } else {
        "wandering"
    };
    let owner = a
        .owner
        .and_then(|o| world.citizens().get(o))
        .map_or(String::new(), |c| {
            format!(", pet of {}", hud::citizen_name(world, c))
        });
    format!("{}, {act}{owner}", if a.tame() { "tame" } else { "wild" })
}

fn monster_state(m: &sim::Monster) -> String {
    let act = if m.body.hurt() { "wounded" } else { "prowling" };
    format!("{}, {act}", capital(m.breed.name()))
}

/// What a raider is doing: leaving, hurt or sneaking come before what the
/// band is about.
fn raider_act(leaving: bool, hurt: bool, hidden: bool, drive: String) -> String {
    if leaving {
        "leaving".to_string()
    } else if hurt {
        "wounded".to_string()
    } else if hidden {
        "sneaking".to_string()
    } else {
        drive
    }
}

fn raider_state(world: &World, r: &sim::Raider) -> String {
    let band = world.bands().iter().find(|b| b.party == r.band);
    let town = band.map_or(String::new(), |b| {
        format!(
            " of {}",
            world.world_map().settlements[usize::from(b.from)].name
        )
    });
    let kind = band
        .and_then(|b| b.sneak)
        .map_or("raider", |s| s.threat.name());
    let drive = band.map_or(String::new(), |b| b.words());
    let act = raider_act(r.leaving, r.body.hurt(), world.raider_hidden(r.band), drive);
    format!("{}{town}, {act}", capital(kind))
}

fn citizen_state(world: &World, id: CitizenId, c: &sim::Citizen) -> String {
    let doing = hud::doing(world, id, c);
    if c.body.is_whole() {
        doing
    } else {
        format!("Wounded, {}", doing.to_lowercase())
    }
}

/// Every unit on the map, in the order the panel lists them.
pub fn entries(world: &World) -> Vec<Entry> {
    let mut out = Vec::new();
    for (id, c) in world.citizens().iter() {
        out.push(Entry {
            unit: Unit::Citizen(id),
            group: Group::Citizens,
            name: hud::citizen_name(world, c),
            state: citizen_state(world, id, c),
            at: c.pos,
        });
    }
    let mut animals = Vec::new();
    for (id, a) in world.animals().iter() {
        animals.push(Entry {
            unit: Unit::Animal(id),
            group: if a.fights() {
                Group::Enemies
            } else {
                Group::Animals
            },
            name: capital(a.species.name()),
            state: animal_state(world, a),
            at: a.pos,
        });
    }
    animals.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(animals);
    for m in world.monsters() {
        out.push(Entry {
            unit: Unit::Monster(m.id),
            group: Group::Enemies,
            name: m.name.clone(),
            state: monster_state(m),
            at: m.pos,
        });
    }
    for (id, r) in world.raiders().iter() {
        out.push(Entry {
            unit: Unit::Raider(id),
            group: Group::Enemies,
            name: world.people().get(r.person).name(),
            state: raider_state(world, r),
            at: r.pos,
        });
    }
    let guests = world.stay().map(|s| {
        let at = world.stay_spot().unwrap_or(s.at);
        (s.kind.name(), "at the tavern", &s.party.members, at)
    });
    let caravan = world
        .visit()
        .map(|v| ("trader", "at the depot", &v.party.members, v.depot));
    for (kind, place, members, at) in guests.into_iter().chain(caravan) {
        for &person in members {
            out.push(Entry {
                unit: Unit::Visitor(person),
                group: Group::Visitors,
                name: world.people().get(person).name(),
                state: format!("{}, {place}", capital(kind)),
                at,
            });
        }
    }
    out
}

/// How far above or below the level on show a place is.
fn level_words(from: i32, at: i32) -> String {
    let by = at - from;
    match by.cmp(&0) {
        std::cmp::Ordering::Equal => "here".to_string(),
        std::cmp::Ordering::Greater => format!("{by} up"),
        std::cmp::Ordering::Less => format!("{} down", -by),
    }
}

fn row(e: &Entry, shown_z: i32) -> Row {
    let action = Action::Units(Click::Track(e.unit));
    let place = format!("{},{} {}", e.at.x, e.at.y, level_words(shown_z, e.at.z));
    let name = Cell::text(&e.name).tone(if e.group == Group::Enemies {
        Tone::Bad
    } else {
        Tone::Normal
    });
    Row {
        action: Some(action),
        cells: vec![
            name,
            Cell::text(&e.state).tone(Tone::Dim),
            Cell::text(&place).tone(Tone::Dim),
        ],
        flat: Some((Some(action), format!("{}: {}, {place}", e.name, e.state))),
    }
}

fn matches(e: &Entry, find: &str) -> bool {
    let find = find.to_lowercase();
    format!("{} {}", e.name, e.state)
        .to_lowercase()
        .contains(&find)
}

/// The Units panel: the group tabs, a find cell and Follow, then a table
/// for each group. `typing` is the find text being typed, if any.
pub fn page(world: &World, view: &View, typing: Option<&str>) -> Page {
    let shown = typing.unwrap_or(&view.units.find);
    let mut tabs = vec![(
        "All",
        Action::Units(Click::Tab(None)),
        view.units.tab.is_none(),
    )];
    tabs.extend(Group::ALL.map(|g| {
        (
            g.name(),
            Action::Units(Click::Tab(Some(g))),
            view.units.tab == Some(g),
        )
    }));
    let mut find = vec![Cell::new(
        Some(Action::Edit(Field::UnitFind)),
        format!("Find: {shown}{}", if typing.is_some() { "_" } else { "" }),
    )];
    if !shown.is_empty() {
        find.push(Cell::new(Some(Action::Units(Click::ClearFind)), "Clear"));
    }
    find.push(widgets::toggle("Follow", view.follow, Action::ToggleFollow));
    let mut blocks = vec![
        Block::Header(Cell::text("Units (F)")),
        widgets::tab_strip(&tabs),
        Block::Line(find),
    ];
    let all = entries(world);
    let mut any = false;
    for group in Group::ALL {
        if view.units.tab.is_some_and(|t| t != group) {
            continue;
        }
        let rows: Vec<Row> = all
            .iter()
            .filter(|e| e.group == group && matches(e, shown))
            .map(|e| row(e, view.z))
            .collect();
        if rows.is_empty() {
            continue;
        }
        any = true;
        blocks.push(Block::Section(format!("{} ({})", group.name(), rows.len())));
        blocks.push(widgets::flex(
            widgets::table(&COLUMNS, rows),
            &[0, 1],
            WORDS_LEAST,
        ));
    }
    if !any {
        blocks.push(Block::Empty("No units".to_string()));
    }
    Page { blocks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::Kind;
    use crate::tests::{test_view, world_sim};
    use crate::{Sim, dispatch};
    use sim::{Command, Species};

    fn person_of(world: &World, n: usize) -> PersonId {
        world
            .citizens()
            .iter()
            .nth(n)
            .and_then(|(_, c)| c.person)
            .unwrap()
    }

    fn citizen_pos(world: &World) -> Pos {
        world.citizens().iter().next().unwrap().1.pos
    }

    fn animal_near(world: &World, species: Species, tame: bool) -> AnimalId {
        world
            .animals()
            .iter()
            .filter(|(_, a)| a.species == species && a.tame() == tame)
            .map(|(id, _)| id)
            .last()
            .unwrap()
    }

    fn party(from: sim::SettlementId, id: u32, people: &[PersonId]) -> sim::Party {
        sim::Party {
            id,
            purpose: sim::Purpose::Visitor(sim::VisitorKind::Performer),
            members: people.to_vec(),
            from,
            route: Vec::new(),
            leg: 0,
            days_left: 0,
            homeward: false,
            bound_for: None,
            treaty: None,
            agreed: None,
        }
    }

    /// A colony with one of each kind of unit.
    struct Crowd {
        sim: Sim,
        wild: AnimalId,
        tame: AnimalId,
        giant: AnimalId,
        beast: u32,
        raider: RaiderId,
        guest: PersonId,
        trader: PersonId,
    }

    fn crowd() -> Crowd {
        let mut sim = world_sim();
        let at = citizen_pos(&sim.world);
        let (raid_person, guest, trader) = (
            person_of(&sim.world, 0),
            person_of(&sim.world, 1),
            person_of(&sim.world, 2),
        );
        let near = |dx| Pos::new(at.x + dx, at.y, at.z);
        let world = &mut sim.world;
        world.submit(Command::SpawnAnimal {
            at: near(1),
            species: Species::Fernstag,
        });
        world.submit(Command::SpawnTame {
            at: near(2),
            species: Species::Tuskhog,
        });
        world.submit(Command::SpawnAnimal {
            at: near(3),
            species: Species::DireWolf,
        });
        world.apply_pending();
        let beast = world.put_beast_for_tests(near(4));
        world.put_raider_for_tests(raid_person, 4_000, near(5));
        let raider = world.raiders().iter().next().unwrap().0;
        let from = near_town(world);
        world.begin_stay_for_tests(
            party(from, 4_001, &[guest]),
            sim::VisitorKind::Performer,
            near(6),
        );
        world.begin_visit_for_tests(&party(from, 4_002, &[trader]), near(7));
        Crowd {
            wild: animal_near(world, Species::Fernstag, false),
            tame: animal_near(world, Species::Tuskhog, true),
            giant: animal_near(world, Species::DireWolf, false),
            sim,
            beast,
            raider,
            guest,
            trader,
        }
    }

    /// A colony with a wild animal beside the first citizen, and nothing
    /// that would stop the world from stepping.
    fn calm() -> (Sim, AnimalId) {
        let mut sim = world_sim();
        let at = citizen_pos(&sim.world);
        sim.world.submit(Command::SpawnAnimal {
            at: Pos::new(at.x + 1, at.y, at.z),
            species: Species::Fernstag,
        });
        sim.world.apply_pending();
        let id = animal_near(&sim.world, Species::Fernstag, false);
        (sim, id)
    }

    fn wounded() -> sim::Body {
        sim::Body::wounded_for_tests()
    }

    fn near_town(world: &World) -> sim::SettlementId {
        let map = world.world_map();
        (0..map.settlements.len() as sim::SettlementId)
            .find(|&t| map.days_away[usize::from(t)].is_some())
            .unwrap()
    }

    fn group_of(list: &[Entry], unit: Unit) -> Group {
        list.iter().find(|e| e.unit == unit).unwrap().group
    }

    #[test]
    fn the_list_has_each_unit_kind_in_its_group() {
        let c = crowd();
        let list = entries(&c.sim.world);
        let first = c.sim.world.citizens().iter().next().unwrap().0;
        assert_eq!(group_of(&list, Unit::Citizen(first)), Group::Citizens);
        assert_eq!(group_of(&list, Unit::Animal(c.wild)), Group::Animals);
        assert_eq!(group_of(&list, Unit::Animal(c.tame)), Group::Animals);
        assert_eq!(group_of(&list, Unit::Monster(c.beast)), Group::Enemies);
        assert_eq!(group_of(&list, Unit::Raider(c.raider)), Group::Enemies);
        assert_eq!(group_of(&list, Unit::Visitor(c.guest)), Group::Visitors);
        assert_eq!(group_of(&list, Unit::Visitor(c.trader)), Group::Visitors);
        let giant = c.sim.world.animals().get(c.giant).unwrap();
        let want = if giant.fights() {
            Group::Enemies
        } else {
            Group::Animals
        };
        assert_eq!(group_of(&list, Unit::Animal(c.giant)), want);
        let citizens = list.iter().filter(|e| e.group == Group::Citizens).count();
        assert_eq!(citizens, c.sim.world.citizens().len());
    }

    #[test]
    fn a_unit_is_listed_where_it_is_with_a_word_for_what_it_does() {
        let c = crowd();
        let list = entries(&c.sim.world);
        let state = |u: Unit| list.iter().find(|e| e.unit == u).unwrap().state.clone();
        assert!(state(Unit::Animal(c.wild)).starts_with("wild, "));
        assert!(state(Unit::Animal(c.tame)).starts_with("tame, "));
        assert!(state(Unit::Monster(c.beast)).ends_with(", prowling"));
        assert!(state(Unit::Raider(c.raider)).starts_with("Raider"));
        assert_eq!(state(Unit::Visitor(c.guest)), "Performer, at the tavern");
        assert_eq!(state(Unit::Visitor(c.trader)), "Trader, at the depot");
        let at = |u: Unit| list.iter().find(|e| e.unit == u).unwrap().at;
        for e in &list {
            assert_eq!(Some(e.at), e.unit.pos(&c.sim.world));
        }
        assert_eq!(at(Unit::Monster(c.beast)).z, citizen_pos(&c.sim.world).z);
    }

    #[test]
    fn the_page_groups_filters_and_finds() {
        let c = crowd();
        let mut view = test_view();
        let text = |view: &View| format!("{:?}", page(&c.sim.world, view, None));
        let all = text(&view);
        for g in Group::ALL {
            assert!(all.contains(&format!("{} (", g.name())), "{}", g.name());
        }
        view.units.tab = Some(Group::Visitors);
        let only = text(&view);
        assert!(only.contains("Visitors ("));
        assert!(!only.contains("Citizens ("));
        view.units.tab = None;
        view.units.find = "trader".to_string();
        let found = text(&view);
        assert!(found.contains("at the depot"));
        assert!(!found.contains("at the tavern"));
        assert!(found.contains("Clear"));
        view.units.find = "zzzz".to_string();
        assert!(text(&view).contains("No units"));
        let typed = format!("{:?}", page(&c.sim.world, &view, Some("tav")));
        assert!(typed.contains("Find: tav_"));
        assert!(typed.contains("at the tavern"));
    }

    #[test]
    fn the_page_marks_its_tab_and_follow() {
        let c = crowd();
        let mut view = test_view();
        view.units.tab = Some(Group::Enemies);
        assert!(view.active(Action::Units(Click::Tab(Some(Group::Enemies)))));
        assert!(!view.active(Action::Units(Click::Tab(None))));
        view.units.tab = None;
        assert!(view.active(Action::Units(Click::Tab(None))));
        let unit = Unit::Raider(c.raider);
        assert!(!view.active(Action::Units(Click::Track(unit))));
        view.units.tracked = Some(unit);
        assert!(view.active(Action::Units(Click::Track(unit))));
        assert!(!view.active(Action::Units(Click::Track(Unit::Monster(c.beast)))));
    }

    #[test]
    fn level_words_say_up_down_or_here() {
        assert_eq!(level_words(5, 5), "here");
        assert_eq!(level_words(5, 8), "3 up");
        assert_eq!(level_words(5, 2), "3 down");
    }

    #[test]
    fn animal_states_read_in_words() {
        let c = crowd();
        let wild = c.sim.world.animals().get(c.wild).unwrap().clone();
        let hunter = c.sim.world.citizens().iter().next().unwrap().0;
        let w = &c.sim.world;
        assert!(animal_state(w, &wild).starts_with("wild, "));
        let mut a = wild.clone();
        a.fleeing = true;
        assert_eq!(animal_state(w, &a), "wild, fleeing");
        let mut a = wild.clone();
        a.wounds = 1;
        assert_eq!(animal_state(w, &a), "wild, wounded");
        let mut a = wild.clone();
        a.rest = 5;
        assert_eq!(animal_state(w, &a), "wild, resting");
        let mut a = wild.clone();
        a.hunter = Some(hunter);
        assert_eq!(animal_state(w, &a), "wild, hunted");
        let giant = c.sim.world.animals().get(c.giant).unwrap().clone();
        let mut a = giant.clone();
        a.wounds = 1;
        assert_eq!(animal_state(w, &a), "wild, hostile");
        let mut a = wild.clone();
        a.order = Some(sim::AnimalOrder::Tame);
        a.hunter = Some(hunter);
        assert_eq!(animal_state(w, &a), "wild, being tamed");
        let tame = c.sim.world.animals().get(c.tame).unwrap().clone();
        let mut a = tame.clone();
        a.rest = 0;
        assert_eq!(animal_state(w, &a), "tame, grazing");
        a.rest = 4;
        assert_eq!(animal_state(w, &a), "tame, resting");
        let (owner, cz) = w.citizens().iter().next().unwrap();
        a.rest = 0;
        a.owner = Some(owner);
        let pet = animal_state(w, &a);
        assert_eq!(
            pet,
            format!("tame, grazing, pet of {}", hud::citizen_name(w, cz))
        );
    }

    #[test]
    fn clicking_a_row_centres_on_where_the_unit_is_now() {
        let (mut sim, wild) = calm();
        let unit = Unit::Animal(wild);
        let was = unit.pos(&sim.world).unwrap();
        let mut now = was;
        for _ in 0..4_000 {
            sim.world.step();
            now = unit.pos(&sim.world).unwrap();
            if now != was {
                break;
            }
        }
        assert_ne!(now, was, "the animal wandered off");
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Units(Click::Track(unit)));
        assert_eq!(view.look_at, Some(now));
        assert_eq!(view.z, now.z);
        assert_eq!(view.units.tracked, Some(unit));
        assert_eq!(view.selected, None);
    }

    #[test]
    fn a_raider_act_comes_in_the_order_leaving_hurt_sneaking_then_the_band() {
        let act = |l, h, s| raider_act(l, h, s, "advancing".to_string());
        assert_eq!(act(true, true, true), "leaving");
        assert_eq!(act(false, true, true), "wounded");
        assert_eq!(act(false, false, true), "sneaking");
        assert_eq!(act(false, false, false), "advancing");
    }

    #[test]
    fn raider_monster_and_citizen_states_read_in_words() {
        let c = crowd();
        let w = &c.sim.world;
        let raider = w.raiders().get(c.raider).unwrap().clone();
        assert_eq!(raider_state(w, &raider), "Raider, ");
        let mut r = raider.clone();
        r.leaving = true;
        assert_eq!(raider_state(w, &r), "Raider, leaving");
        let mut r = raider.clone();
        r.body = wounded();
        assert_eq!(raider_state(w, &r), "Raider, wounded");
        let (id, cz) = w.citizens().iter().next().unwrap();
        let whole = citizen_state(w, id, cz);
        assert!(!whole.starts_with("Wounded"));
        let mut hurt = cz.clone();
        hurt.body = wounded();
        let said = citizen_state(w, id, &hurt);
        assert!(said.starts_with("Wounded, "), "{said}");
        let mut m = w
            .monsters()
            .iter()
            .find(|m| m.id == c.beast)
            .unwrap()
            .clone();
        m.body = wounded();
        assert!(monster_state(&m).ends_with(", wounded"));
        m.body = sim::Body::default();
        assert!(monster_state(&m).ends_with(", prowling"));
    }

    #[test]
    fn clicking_a_citizen_row_selects_and_centres_on_them() {
        let mut c = crowd();
        let (id, pos) = {
            let (id, cz) = c.sim.world.citizens().iter().next().unwrap();
            (id, cz.pos)
        };
        let mut view = test_view();
        view.units.tracked = Some(Unit::Animal(c.wild));
        dispatch(
            &mut view,
            &mut c.sim,
            Action::Units(Click::Track(Unit::Citizen(id))),
        );
        assert_eq!(view.selected, Some(id));
        assert_eq!(view.look_at, Some(pos));
        assert_eq!(view.units.tracked, None);
    }

    #[test]
    fn clicking_a_gone_unit_does_nothing() {
        let mut c = crowd();
        let mut view = test_view();
        let gone = Unit::Monster(u32::MAX);
        dispatch(&mut view, &mut c.sim, Action::Units(Click::Track(gone)));
        assert_eq!(view.look_at, None);
        assert_eq!(view.units.tracked, None);
    }

    #[test]
    fn follow_keeps_the_camera_on_the_unit_and_a_pan_lets_go() {
        let (mut sim, wild) = calm();
        let unit = Unit::Animal(wild);
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Units(Click::Track(unit)));
        dispatch(&mut view, &mut sim, Action::ToggleFollow);
        assert!(view.follow);
        assert!(view.active(Action::ToggleFollow));
        let start = unit.pos(&sim.world).unwrap();
        let mut moved = false;
        for _ in 0..4_000 {
            sim.world.step();
            view.keep_on_followed(&sim.world);
            let now = unit.pos(&sim.world).unwrap();
            assert_eq!(view.look_at, Some(now), "the camera stays on the unit");
            assert_eq!(view.z, now.z);
            moved |= now != start;
        }
        assert!(moved, "the unit moved while followed");
        view.stop_follow_on_pan(false, false);
        assert!(view.follow, "no pan, still following");
        view.stop_follow_on_pan(true, false);
        assert!(!view.follow);
        view.follow = true;
        view.stop_follow_on_pan(false, true);
        assert!(!view.follow, "a middle drag lets go too");
        let stay = view.look_at;
        sim.world.step();
        view.keep_on_followed(&sim.world);
        assert_eq!(view.look_at, stay, "a pan stops the camera following");
    }

    #[test]
    fn follow_ends_when_the_unit_is_gone() {
        let mut c = crowd();
        let mut view = test_view();
        view.units.tracked = Some(Unit::Monster(u32::MAX));
        view.follow = true;
        view.keep_on_followed(&c.sim.world);
        assert!(!view.follow);
        assert_eq!(view.units.tracked, None);
        dispatch(&mut view, &mut c.sim, Action::ToggleFollow);
        assert!(!view.follow, "nothing to follow");
    }

    #[test]
    fn follow_lets_go_when_another_citizen_is_picked_or_the_card_closes() {
        let mut c = crowd();
        let mut view = test_view();
        let unit = Unit::Animal(c.wild);
        dispatch(&mut view, &mut c.sim, Action::Units(Click::Track(unit)));
        dispatch(&mut view, &mut c.sim, Action::CloseCard);
        assert_eq!(view.units.tracked, None);
        dispatch(&mut view, &mut c.sim, Action::Units(Click::Track(unit)));
        let id = c.sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut view, &mut c.sim, Action::SelectCitizen(id));
        assert_eq!(view.units.tracked, None);
    }

    #[test]
    fn an_alert_for_a_live_unit_jumps_to_where_it_is_now() {
        let mut c = crowd();
        let unit = Unit::Monster(c.beast);
        let was = unit.pos(&c.sim.world).unwrap();
        let old = Pos::new(was.x + 2, was.y, was.z);
        assert_eq!(
            subject(&c.sim.world, Kind::BeastComes, Some(old)),
            Some(unit)
        );
        let go = crate::alerts::go_to(Some(unit), Some(old));
        let mut view = test_view();
        dispatch(&mut view, &mut c.sim, go.unwrap());
        assert_eq!(view.look_at, Some(was), "the unit's place, not the alert's");
        let gone = crate::alerts::go_to(Some(Unit::Monster(u32::MAX)), Some(old));
        dispatch(&mut view, &mut c.sim, gone.unwrap());
        assert_eq!(
            view.look_at,
            Some(old),
            "a gone unit falls back to the old spot"
        );
    }

    #[test]
    fn an_alert_without_a_unit_goes_to_its_place_and_without_a_place_nowhere() {
        let at = Pos::new(1, 2, 3);
        assert_eq!(crate::alerts::go_to(None, Some(at)), Some(Action::Goto(at)));
        assert_eq!(crate::alerts::go_to(None, None), None);
        assert_eq!(crate::alerts::go_to(Some(Unit::Monster(1)), None), None);
    }

    #[test]
    fn the_subject_of_an_alert_is_the_nearest_unit_of_its_sort() {
        let c = crowd();
        let w = &c.sim.world;
        let raider = Unit::Raider(c.raider);
        let at = raider.pos(w).unwrap();
        for kind in [
            Kind::RaidersOnMap,
            Kind::Ambush,
            Kind::ThiefSeen,
            Kind::ChildTaken,
        ] {
            assert_eq!(subject(w, kind, Some(at)), Some(raider), "{kind:?}");
        }
        let far = Pos::new(at.x + SUBJECT_RANGE + 1, at.y, at.z);
        assert_eq!(subject(w, Kind::RaidersOnMap, Some(far)), None);
        let up = Pos::new(at.x, at.y, at.z + 1);
        assert_eq!(subject(w, Kind::RaidersOnMap, Some(up)), None);
        let edge = Pos::new(at.x + SUBJECT_RANGE, at.y, at.z);
        assert_eq!(subject(w, Kind::RaidersOnMap, Some(edge)), Some(raider));
        assert_eq!(subject(w, Kind::RaidersOnMap, None), None);
        assert_eq!(subject(w, Kind::Death, Some(at)), None);
        let beast = Unit::Monster(c.beast);
        let b = beast.pos(w).unwrap();
        assert_eq!(subject(w, Kind::ForgottenBeast, Some(b)), Some(beast));
        let giant = c.giant;
        let g = w.animals().get(giant).unwrap();
        if g.species.is_giant() {
            assert_eq!(
                subject(w, Kind::GiantSeen, Some(g.pos)),
                Some(Unit::Animal(giant))
            );
        }
    }

    #[test]
    fn a_ping_on_a_unit_alert_row_hovers_where_the_unit_is_now() {
        let c = crowd();
        let unit = Unit::Raider(c.raider);
        let now = unit.pos(&c.sim.world).unwrap();
        let was = Pos::new(0, 0, 0);
        let jump = Action::Units(Click::Jump(unit, was));
        let ping = |hovered| crate::ui::map::ping_of([(hovered, jump)], &c.sim.world);
        assert_eq!(ping(true), Some(now));
        assert_eq!(ping(false), None);
        let gone = Action::Units(Click::Jump(Unit::Monster(u32::MAX), was));
        assert_eq!(
            crate::ui::map::ping_of([(true, gone)], &c.sim.world),
            Some(was)
        );
    }

    #[test]
    fn a_beast_alert_and_its_news_line_open_on_the_beast_where_it_is_now() {
        let mut c = crowd();
        let beast = Unit::Monster(c.beast);
        let here = beast.pos(&c.sim.world).unwrap();
        let said = Pos::new(here.x + 1, here.y, here.z);
        let mut watch = crate::alerts::Watch::default();
        watch.note(&c.sim.world, &[sim::Event::BeastComes { at: said }]);
        let alerts = watch.alerts(&c.sim.world);
        let alert = alerts.iter().find(|a| a.kind == Kind::BeastComes).unwrap();
        assert_eq!(alert.go(), Some(Action::Units(Click::Jump(beast, said))));
        let line = watch.log().find(|e| e.kind == Kind::BeastComes).unwrap();
        assert_eq!(line.go(), Some(Action::Units(Click::Jump(beast, said))));
        let mut view = test_view();
        dispatch(&mut view, &mut c.sim, alert.go().unwrap());
        assert_eq!(view.look_at, Some(here));
        let tame = sim::Event::FireStarted { at: said };
        watch.note(&c.sim.world, &[tame]);
        let fire = watch.alerts(&c.sim.world);
        let fire = fire.iter().find(|a| a.kind == Kind::FireStarted).unwrap();
        assert_eq!(
            fire.go(),
            Some(Action::Goto(said)),
            "a place alert stays put"
        );
    }

    #[test]
    fn the_units_panel_is_reachable_by_clicking_and_by_f_and_opens_with_rows_to_click() {
        use bevy::prelude::KeyCode;
        assert!(
            crate::bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(crate::Panel::Units))
        );
        assert!(
            crate::binds::KEYS
                .iter()
                .any(|k| (k.1, k.2) == (KeyCode::KeyF, Action::Panel(crate::Panel::Units)))
        );
        let mut c = crowd();
        let mut view = test_view();
        dispatch(&mut view, &mut c.sim, Action::Panel(crate::Panel::Units));
        assert_eq!(view.panel, Some(crate::Panel::Units));
        let rows = crate::panels::side_rows(&c.sim, &view);
        assert_eq!(rows[0][0].1, "Units (F)");
        let raider = Unit::Raider(c.raider);
        assert!(
            rows.iter()
                .flatten()
                .any(|cell| cell.0 == Some(Action::Units(Click::Track(raider))))
        );
    }

    #[test]
    fn rows_say_where_each_unit_is_and_enemies_are_marked() {
        let c = crowd();
        let mut view = test_view();
        let at = citizen_pos(&c.sim.world);
        view.z = at.z;
        view.panel = Some(crate::Panel::Units);
        let rows = crate::panels::side_rows(&c.sim, &view);
        let places: Vec<&str> = rows.iter().flatten().map(|cell| cell.1.as_str()).collect();
        let here = format!("{},{} here", at.x, at.y);
        assert!(places.iter().any(|t| t.ends_with(&here)), "{places:?}");
        view.z = at.z + 2;
        let rows = crate::panels::side_rows(&c.sim, &view);
        let up = format!("{},{} 2 down", at.x, at.y);
        assert!(rows.iter().flatten().any(|cell| cell.1.ends_with(&up)));
        view.units.tab = Some(Group::Visitors);
        assert!(!format!("{:?}", page(&c.sim.world, &view, None)).contains("Bad"));
        view.units.tab = Some(Group::Enemies);
        assert!(format!("{:?}", page(&c.sim.world, &view, None)).contains("Bad"));
        view.units.tab = None;
        view.units.find = String::new();
        assert!(!format!("{:?}", page(&c.sim.world, &view, None)).contains("Clear"));
    }

    #[test]
    fn the_find_matches_name_or_state_ignoring_case() {
        let e = Entry {
            unit: Unit::Monster(1),
            group: Group::Enemies,
            name: "Gorgan".to_string(),
            state: "Giant, prowling".to_string(),
            at: Pos::new(0, 0, 0),
        };
        assert!(matches(&e, ""));
        assert!(matches(&e, "gorg"));
        assert!(matches(&e, "GIANT"));
        assert!(matches(&e, "prowl"));
        assert!(!matches(&e, "wolf"));
    }

    #[test]
    fn the_tab_strip_lights_the_open_group_and_clicks_change_it() {
        let mut c = crowd();
        let mut view = test_view();
        fn strip(sim: &Sim, view: &View) -> Block {
            page(&sim.world, view, None).blocks[1].clone()
        }
        let want = |open: Option<Group>| {
            let mut tabs = vec![("All", Action::Units(Click::Tab(None)), open.is_none())];
            tabs.extend(Group::ALL.map(|g| {
                (
                    g.name(),
                    Action::Units(Click::Tab(Some(g))),
                    open == Some(g),
                )
            }));
            widgets::tab_strip(&tabs)
        };
        assert_eq!(strip(&c.sim, &view), want(None));
        dispatch(
            &mut view,
            &mut c.sim,
            Action::Units(Click::Tab(Some(Group::Enemies))),
        );
        assert_eq!(view.units.tab, Some(Group::Enemies));
        assert_eq!(strip(&c.sim, &view), want(Some(Group::Enemies)));
        dispatch(&mut view, &mut c.sim, Action::Units(Click::Tab(None)));
        assert_eq!(view.units.tab, None);
        view.units.find = "x".to_string();
        dispatch(&mut view, &mut c.sim, Action::Units(Click::ClearFind));
        assert_eq!(view.units.find, "");
        assert!(!format!("{:?}", page(&c.sim.world, &view, None)).contains("No units"));
    }

    #[test]
    fn tracking_a_unit_drops_the_selected_citizen_and_the_active_mark_follows() {
        let mut c = crowd();
        let mut view = test_view();
        let id = c.sim.world.citizens().iter().next().unwrap().0;
        let citizen = Unit::Citizen(id);
        dispatch(&mut view, &mut c.sim, Action::Units(Click::Track(citizen)));
        assert!(view.active(Action::Units(Click::Track(citizen))));
        let other = c.sim.world.citizens().iter().nth(1).unwrap().0;
        assert!(!view.active(Action::Units(Click::Track(Unit::Citizen(other)))));
        dispatch(
            &mut view,
            &mut c.sim,
            Action::Units(Click::Track(Unit::Animal(c.wild))),
        );
        assert_eq!(view.selected, None);
        assert!(!view.active(Action::Units(Click::Track(citizen))));
    }

    #[test]
    fn the_nearest_of_two_is_the_subject_and_only_a_wild_giant_is_a_giant() {
        let mut c = crowd();
        let w = &mut c.sim.world;
        let wolf = w.animals().get(c.giant).unwrap().pos;
        let fern = w.animals().get(c.wild).unwrap().pos;
        assert_eq!(
            subject(w, Kind::GiantSeen, Some(fern)),
            Some(Unit::Animal(c.giant)),
            "a small grazer is no giant"
        );
        w.submit(Command::SpawnAnimal {
            at: Pos::new(wolf.x + 3, wolf.y, wolf.z),
            species: Species::DireWolf,
        });
        w.apply_pending();
        let far = w.animals().iter().map(|(id, _)| id).max().unwrap();
        assert_ne!(far, c.giant);
        assert_eq!(
            subject(w, Kind::GiantSeen, Some(wolf)),
            Some(Unit::Animal(c.giant))
        );
        let beast = w.monsters().iter().find(|m| m.id == c.beast).unwrap().pos;
        w.put_beast_for_tests(Pos::new(beast.x + 3, beast.y, beast.z));
        assert_eq!(
            subject(w, Kind::BeastComes, Some(beast)),
            Some(Unit::Monster(c.beast))
        );
        let raider = w.raiders().get(c.raider).unwrap().pos;
        let person = person_of(w, 0);
        w.put_raider_for_tests(person, 4_000, Pos::new(raider.x + 3, raider.y, raider.z));
        assert_eq!(
            subject(w, Kind::Ambush, Some(raider)),
            Some(Unit::Raider(c.raider))
        );
    }
}
