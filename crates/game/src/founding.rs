//! The founding screen: name the colony, pick its founders from the
//! world's people and spend a budget of points on what they bring.

use crate::newworld::{button, text};
use crate::site::{Chosen, Picking};
use crate::{START_CITIZENS, START_SEEDS, START_SUPPLIES, Screen, button_color, saves, site_sim};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use sim::{ItemKind, MaterialId, PersonId, Register, Rng, Species, material, place_name};

pub const BUDGET: u32 = 1500;
pub const CITIZEN_COST: u32 = 100;
pub const MIN_FOUNDERS: usize = 3;
pub const MAX_FOUNDERS: usize = 12;
/// People listed on one page.
pub const PAGE: usize = 14;
const NAME_LEN: usize = 24;
const PARTY_SALT: u64 = 0x3c6e_f372_fe94_f82b;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Goods(MaterialId),
    Item(ItemKind),
    Tame(Species),
}

impl Supply {
    pub const ALL: [Supply; 12] = [
        Supply::Goods(material::FOOD),
        Supply::Goods(material::DRINK),
        Supply::Goods(material::SUNROOT_SEED),
        Supply::Goods(material::DIMCAP_SEED),
        Supply::Goods(material::WOOD),
        Supply::Goods(material::STONE),
        Supply::Goods(material::METAL),
        Supply::Item(ItemKind::Pick),
        Supply::Item(ItemKind::Axe),
        Supply::Tame(Species::Fernstag),
        Supply::Tame(Species::Burrowhop),
        Supply::Tame(Species::Tuskhog),
    ];

    /// Points for one unit.
    pub fn cost(self) -> u32 {
        match self {
            Supply::Goods(material::SUNROOT_SEED | material::DIMCAP_SEED) => 2,
            Supply::Goods(material::METAL) => 5,
            Supply::Goods(_) => 1,
            Supply::Item(_) => 20,
            Supply::Tame(_) => 40,
        }
    }

    /// Units one press of + or - adds or takes.
    pub fn step(self) -> u16 {
        match self {
            Supply::Goods(_) => 10,
            Supply::Item(_) | Supply::Tame(_) => 1,
        }
    }

    pub fn name(self) -> String {
        let name = match self {
            Supply::Goods(m) => crate::render::material_name(m).to_owned(),
            Supply::Item(ItemKind::Pick) => "pick".to_owned(),
            Supply::Item(ItemKind::Axe) => "axe".to_owned(),
            Supply::Item(_) => "item".to_owned(),
            Supply::Tame(s) => format!("tame {}", s.name()),
        };
        let mut name = name;
        name[..1].make_ascii_uppercase();
        name
    }

    fn default_amount(self) -> u16 {
        match self {
            Supply::Goods(material::FOOD | material::DRINK) => START_SUPPLIES,
            Supply::Goods(material::SUNROOT_SEED | material::DIMCAP_SEED) => START_SEEDS,
            _ => 0,
        }
    }
}

/// What a colony starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub name: String,
    pub founders: Vec<PersonId>,
    /// Units of each of [`Supply::ALL`].
    pub amounts: [u16; Supply::ALL.len()],
}

impl Plan {
    /// The usual embark: a party of [`START_CITIZENS`] from the living,
    /// drawn by the site, with food, drink and seed.
    pub fn standard(people: &Register, site_seed: u64) -> Plan {
        let mut rng = Rng::mixed(site_seed ^ PARTY_SALT);
        Plan {
            name: place_name(site_seed),
            founders: people.party(START_CITIZENS as usize, &mut rng, &[]),
            amounts: Supply::ALL.map(Supply::default_amount),
        }
    }

    pub fn supplies(&self) -> impl Iterator<Item = (Supply, u16)> + '_ {
        Supply::ALL.into_iter().zip(self.amounts)
    }

    pub fn spent(&self) -> u32 {
        self.founders.len() as u32 * CITIZEN_COST
            + self
                .supplies()
                .map(|(s, n)| s.cost() * u32::from(n))
                .sum::<u32>()
    }

    pub fn left(&self) -> u32 {
        BUDGET.saturating_sub(self.spent())
    }

    /// Takes a person on, with their partner, or leaves them both behind.
    pub fn toggle(&mut self, people: &Register, id: PersonId) -> Result<(), &'static str> {
        let household = people.household(id);
        if self.founders.contains(&id) {
            self.founders.retain(|p| !household.contains(p));
            return Ok(());
        }
        let new: Vec<PersonId> = household
            .into_iter()
            .filter(|p| !self.founders.contains(p))
            .collect();
        if self.founders.len() + new.len() > MAX_FOUNDERS {
            return Err("No more than 12 founders");
        }
        if new.len() as u32 * CITIZEN_COST > self.left() {
            return Err("Not enough points left");
        }
        self.founders.extend(new);
        Ok(())
    }

    /// One step more of a supply, or as much of it as the points left buy.
    pub fn more(&mut self, i: usize) {
        let supply = Supply::ALL[i];
        let afford = (self.left() / supply.cost()).min(u32::from(supply.step())) as u16;
        self.amounts[i] = self.amounts[i].saturating_add(afford);
    }

    pub fn fewer(&mut self, i: usize) {
        self.amounts[i] = self.amounts[i].saturating_sub(Supply::ALL[i].step());
    }

    pub fn type_char(&mut self, c: char) {
        let fits = c.is_ascii_alphanumeric() || (c == ' ' || c == '-' || c == '\'');
        if fits && self.name.len() < NAME_LEN && !(c == ' ' && self.name.is_empty()) {
            self.name.push(c);
        }
    }

    /// Why the colony cannot be founded yet, if it cannot.
    pub fn problem(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            Some("Name the colony")
        } else if self.founders.len() < MIN_FOUNDERS {
            Some("Pick at least 3 founders")
        } else {
            None
        }
    }
}

/// The people who may found a colony: living adults, by family.
pub fn candidates(people: &Register) -> Vec<PersonId> {
    let mut out: Vec<PersonId> = people
        .living()
        .into_iter()
        .filter(|&id| people.get(id).age(people.year) >= sim::ADULT_AGE)
        .collect();
    out.sort_by(|&a, &b| {
        let (a, b) = (people.get(a), people.get(b));
        (&a.family, &a.given).cmp(&(&b.family, &b.given))
    });
    out
}

/// One line of the list: name, age, and partner if any.
pub fn person_line(people: &Register, id: PersonId) -> String {
    let p = people.get(id);
    let mut line = format!("{}, {}", p.name(), p.age(people.year));
    if let Some(partner) = p.partner {
        line += &format!(", partner of {}", people.get(partner).given);
    }
    line
}

#[derive(Resource)]
pub struct Founding {
    pub at: (u32, u32),
    pub chunks: i32,
    pub plan: Plan,
    standard: Plan,
    list: Vec<PersonId>,
    page: usize,
    status: String,
}

impl Founding {
    pub fn new(chosen: &Chosen, at: (u32, u32), chunks: i32) -> Founding {
        let people = &chosen.atlas.people;
        let standard = Plan::standard(people, chosen.atlas.site_seed(at.0, at.1));
        Founding {
            at,
            chunks,
            plan: standard.clone(),
            standard,
            list: candidates(people),
            page: 0,
            status: String::new(),
        }
    }

    fn pages(&self) -> usize {
        self.list.len().div_ceil(PAGE).max(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Person(usize),
    Fewer(usize),
    More(usize),
    PagePrev,
    PageNext,
    Found,
    Standard,
    Back,
}

#[derive(Component)]
struct PickButton(Pick);

#[derive(Component)]
struct PersonText(usize);

#[derive(Component)]
struct SupplyText(usize);

#[derive(Component)]
enum Line {
    Name,
    Points,
    Page,
    Founders,
    Status,
}

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Founding), open)
        .add_systems(
            Update,
            (keys, click, show)
                .chain()
                .run_if(in_state(Screen::Founding)),
        );
}

fn labelled(commands: &mut Commands, tag: Pick, label: impl Bundle, width: f32) -> Entity {
    let label = commands.spawn(label).id();
    commands
        .spawn((
            Hovered::default(),
            Node {
                width: Val::Px(width),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(button_color(false, false)),
            PickButton(tag),
        ))
        .add_child(label)
        .id()
}

fn column(commands: &mut Commands, gap: f32, children: &[Entity]) -> Entity {
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(gap),
            ..default()
        })
        .add_children(children)
        .id()
}

fn line(commands: &mut Commands, gap: f32, children: &[Entity]) -> Entity {
    commands
        .spawn(Node {
            column_gap: Val::Px(gap),
            align_items: AlignItems::Center,
            ..default()
        })
        .add_children(children)
        .id()
}

fn open(mut commands: Commands, chosen: Res<Chosen>) {
    commands.spawn((Camera2d, DespawnOnExit(Screen::Founding)));
    let rows: Vec<Entity> = (0..PAGE)
        .map(|i| {
            labelled(
                &mut commands,
                Pick::Person(i),
                (text("", 15.0), PersonText(i)),
                420.0,
            )
        })
        .collect();
    let prev = button(&mut commands, "<", PickButton(Pick::PagePrev));
    let next = button(&mut commands, ">", PickButton(Pick::PageNext));
    let page = commands.spawn((text("", 15.0), Line::Page)).id();
    let pager = line(&mut commands, 8.0, &[prev, page, next]);
    let heading = commands.spawn(text("People", 18.0)).id();
    let mut left = vec![heading];
    left.extend(rows);
    left.push(pager);
    let left = column(&mut commands, 4.0, &left);

    let supplies: Vec<Entity> = (0..Supply::ALL.len())
        .map(|i| {
            let fewer = button(&mut commands, "-", PickButton(Pick::Fewer(i)));
            let more = button(&mut commands, "+", PickButton(Pick::More(i)));
            let label = commands.spawn((text("", 15.0), SupplyText(i))).id();
            line(&mut commands, 6.0, &[fewer, more, label])
        })
        .collect();
    let heading = commands.spawn(text("Supplies", 18.0)).id();
    let mut right = vec![heading];
    right.extend(supplies);
    let right = column(&mut commands, 4.0, &right);
    let body = line(&mut commands, 40.0, &[left, right]);

    let found = button(&mut commands, "Found the colony", PickButton(Pick::Found));
    let standard = button(&mut commands, "Default", PickButton(Pick::Standard));
    let back = button(&mut commands, "Back", PickButton(Pick::Back));
    let actions = line(&mut commands, 8.0, &[found, standard, back]);
    let title = commands
        .spawn(text(
            format!("Found a colony in {}", chosen.atlas.name),
            28.0,
        ))
        .id();
    let name = commands.spawn((text("", 18.0), Line::Name)).id();
    let points = commands.spawn((text("", 16.0), Line::Points)).id();
    let founders = commands.spawn((text("", 15.0), Line::Founders)).id();
    let status = commands.spawn((text("", 15.0), Line::Status)).id();
    let all = column(
        &mut commands,
        12.0,
        &[title, name, points, body, founders, actions, status],
    );
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            DespawnOnExit(Screen::Founding),
        ))
        .add_child(all);
}

/// Typing names the colony.
fn keys(mut input: MessageReader<KeyboardInput>, mut founding: ResMut<Founding>) {
    for key in input.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        match &key.logical_key {
            Key::Backspace => {
                founding.plan.name.pop();
            }
            _ => {
                if let Some(typed) = &key.text {
                    for c in typed.chars() {
                        founding.plan.type_char(c);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    chosen: Res<Chosen>,
    mut founding: ResMut<Founding>,
    mut buttons: Query<(&Hovered, &PickButton, &mut BackgroundColor)>,
    mut next: ResMut<NextState<Screen>>,
) {
    let pressed = mouse.just_pressed(MouseButton::Left);
    let mut picked = None;
    for (hovered, button, mut color) in &mut buttons {
        let active = match button.0 {
            Pick::Person(i) => founding
                .list
                .get(founding.page * PAGE + i)
                .is_some_and(|id| founding.plan.founders.contains(id)),
            _ => false,
        };
        *color = BackgroundColor(button_color(active, hovered.get()));
        if hovered.get() && pressed {
            picked = Some(button.0);
        }
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        picked = Some(Pick::Back);
    }
    let Some(picked) = picked else {
        return;
    };
    let f = &mut *founding;
    f.status.clear();
    let people = &chosen.atlas.people;
    match picked {
        Pick::Person(i) => {
            if let Some(&id) = f.list.get(f.page * PAGE + i)
                && let Err(e) = f.plan.toggle(people, id)
            {
                e.clone_into(&mut f.status);
            }
        }
        Pick::Fewer(i) => f.plan.fewer(i),
        Pick::More(i) => f.plan.more(i),
        Pick::PagePrev => f.page = f.page.checked_sub(1).unwrap_or(f.pages() - 1),
        Pick::PageNext => f.page = (f.page + 1) % f.pages(),
        Pick::Standard => f.plan = f.standard.clone(),
        Pick::Back => {
            commands.insert_resource(Picking {
                at: f.at,
                chunks: f.chunks,
            });
            next.set(Screen::Site);
        }
        Pick::Found => {
            if let Some(problem) = f.plan.problem() {
                problem.clone_into(&mut f.status);
                return;
            }
            let colony = saves::free_colony(&chosen.dir, f.plan.name.trim());
            let sim = site_sim(&chosen.atlas, f.at, f.chunks, &f.plan)
                .in_dir(chosen.dir.clone(), &colony);
            if let Err(e) = sim.autosave() {
                f.status = format!("Could not save the new colony: {e}");
                return;
            }
            commands.insert_resource(sim);
            next.set(Screen::Playing);
        }
    }
}

type PeopleOnly = (Without<SupplyText>, Without<Line>);

fn show(
    chosen: Res<Chosen>,
    founding: Res<Founding>,
    mut people_text: Query<(&PersonText, &mut Text), PeopleOnly>,
    mut supply_text: Query<(&SupplyText, &mut Text), Without<Line>>,
    mut lines: Query<(&Line, &mut Text)>,
) {
    if !founding.is_changed() {
        return;
    }
    let people = &chosen.atlas.people;
    let f = &*founding;
    for (row, mut text) in &mut people_text {
        text.0 = f
            .list
            .get(f.page * PAGE + row.0)
            .map_or(String::new(), |&id| person_line(people, id));
    }
    for (row, mut text) in &mut supply_text {
        let supply = Supply::ALL[row.0];
        let cost = supply.cost();
        text.0 = format!(
            "{} {} ({cost} point{} each)",
            supply.name(),
            f.plan.amounts[row.0],
            if cost == 1 { "" } else { "s" }
        );
    }
    let founders = f
        .plan
        .founders
        .iter()
        .map(|&id| people.get(id).name())
        .collect::<Vec<_>>()
        .join(", ");
    for (line, mut text) in &mut lines {
        text.0 = match line {
            Line::Name => format!("Name: {}_", f.plan.name),
            Line::Points => format!(
                "Points left: {} of {BUDGET}   Founders cost {CITIZEN_COST} each, {MIN_FOUNDERS} to {MAX_FOUNDERS}",
                f.plan.left()
            ),
            Line::Page => format!("Page {} of {}", f.page + 1, f.pages()),
            Line::Founders => format!("Founders ({}): {founders}", f.plan.founders.len()),
            Line::Status => f.status.clone(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> Register {
        Register::lineage(6, 6)
    }

    #[test]
    fn the_standard_plan_is_the_old_embark_within_budget() {
        let people = people();
        let plan = Plan::standard(&people, 42);
        assert_eq!(plan.founders.len(), START_CITIZENS as usize);
        assert_eq!(plan.spent(), 7 * 100 + 150 + 150 + 2 * 20 * 2);
        assert_eq!(plan.left(), BUDGET - plan.spent());
        for &id in &plan.founders {
            let p = people.get(id);
            assert!(p.alive() && p.age(people.year) >= sim::ADULT_AGE);
        }
        assert_eq!(plan, Plan::standard(&people, 42));
        assert_ne!(plan.founders, Plan::standard(&people, 43).founders);
        assert_eq!(plan.problem(), None);
    }

    #[test]
    fn picking_a_partner_brings_both_and_dropping_one_drops_both() {
        let people = people();
        let mut plan = Plan::standard(&people, 1);
        plan.founders.clear();
        let paired = candidates(&people)
            .into_iter()
            .find(|&id| people.get(id).partner.is_some())
            .expect("someone is paired");
        let partner = people.get(paired).partner.unwrap();
        plan.toggle(&people, paired).unwrap();
        assert_eq!(plan.founders, [paired, partner]);
        plan.toggle(&people, partner).unwrap();
        assert!(plan.founders.is_empty());
        assert_eq!(plan.problem(), Some("Pick at least 3 founders"));
    }

    #[test]
    fn founders_stop_at_twelve_and_at_the_budget() {
        let people = people();
        let mut plan = Plan::standard(&people, 1);
        plan.founders.clear();
        plan.amounts = [0; Supply::ALL.len()];
        let singles: Vec<PersonId> = candidates(&people)
            .into_iter()
            .filter(|&id| people.get(id).partner.is_none())
            .collect();
        for &id in &singles[..MAX_FOUNDERS] {
            plan.toggle(&people, id).unwrap();
        }
        assert_eq!(
            plan.toggle(&people, singles[MAX_FOUNDERS]),
            Err("No more than 12 founders")
        );
        plan.founders.truncate(10);
        plan.amounts[0] += plan.left() as u16 - 99;
        assert_eq!(plan.left(), 99);
        assert_eq!(
            plan.toggle(&people, singles[MAX_FOUNDERS]),
            Err("Not enough points left")
        );
        assert_eq!(plan.founders.len(), 10);
    }

    #[test]
    fn more_buys_what_the_points_allow_and_fewer_stops_at_zero() {
        let people = people();
        let mut plan = Plan::standard(&people, 1);
        let metal = Supply::ALL
            .iter()
            .position(|&s| s == Supply::Goods(material::METAL))
            .unwrap();
        plan.more(metal);
        assert_eq!(plan.amounts[metal], 10);
        let food = 0;
        plan.amounts[food] += plan.left() as u16 - 23;
        plan.more(metal);
        assert_eq!(plan.amounts[metal], 14);
        assert_eq!(plan.left(), 3);
        plan.more(metal);
        assert_eq!(plan.amounts[metal], 14);
        plan.fewer(metal);
        plan.fewer(metal);
        assert_eq!(plan.amounts[metal], 0);
    }

    #[test]
    fn the_name_takes_plain_characters_up_to_a_limit() {
        let mut plan = Plan::standard(&Register::default(), 9);
        plan.name.clear();
        for c in " Iron/Hold\u{e9}'s-1".chars() {
            plan.type_char(c);
        }
        assert_eq!(plan.name, "IronHold's-1");
        assert_eq!(Plan::standard(&Register::default(), 9).name, place_name(9));
        plan.name = "  ".into();
        assert_eq!(plan.problem(), Some("Name the colony"));
        plan.name = "x".repeat(30);
        plan.name.truncate(NAME_LEN);
        plan.type_char('y');
        assert_eq!(plan.name.len(), NAME_LEN);
    }

    #[test]
    fn candidates_are_living_adults_by_family_and_lines_show_age_and_partner() {
        let people = people();
        let list = candidates(&people);
        assert!(list.len() > 100, "{}", list.len());
        let family = |id: PersonId| people.get(id).family.clone();
        assert!(list.windows(2).all(|w| family(w[0]) <= family(w[1])));
        assert!(list.iter().all(|&id| people.get(id).alive()));
        let adult = |id: PersonId| people.get(id).age(people.year) >= sim::ADULT_AGE;
        assert!(list.iter().all(|&id| adult(id)));
        assert!(people.living().into_iter().any(|id| !adult(id)));
        let paired = *list
            .iter()
            .find(|&&id| people.get(id).partner.is_some())
            .unwrap();
        let line = person_line(&people, paired);
        let p = people.get(paired);
        assert!(line.starts_with(&format!("{}, {}", p.name(), p.age(people.year))));
        assert!(line.ends_with(&people.get(p.partner.unwrap()).given));
    }
}
