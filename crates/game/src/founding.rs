//! The founding screen: name the colony, pick the realm its founders come
//! from and how many, and spend a budget of points on what they bring.
//! The founders themselves are drawn at random, never chosen one by one.

use crate::scroll;
use crate::site::{Chosen, Picking};
use crate::ui::screen::{self, button, line, text};
use crate::ui::theme::{self, Size};
use crate::{
    LABORS, START_CITIZENS, START_SEEDS, START_SUPPLIES, START_TOOLS, START_TRIAL_SEEDS, Screen,
    button_color, saves, site_sim_at,
};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use sim::{
    Atlas, Faction, ItemKind, MaterialId, PersonId, Register, Rng, Sex, Species, material,
    place_name,
};

pub const BUDGET: u32 = 1500;
pub const CITIZEN_COST: u32 = 100;
/// Founders up to this many cost nothing; each one past it costs
/// [`CITIZEN_COST`].
pub const FREE_FOUNDERS: usize = 7;
pub const MIN_FOUNDERS: usize = 1;
pub const MAX_FOUNDERS: usize = 12;
const NAME_LEN: usize = 24;
const PARTY_SALT: u64 = 0x3c6e_f372_fe94_f82b;
const DRAW_SALT: u64 = 0xa54f_f53a_5f1d_36f1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Goods(MaterialId),
    Item(ItemKind),
    Tame(Species),
}

impl Supply {
    pub const ALL: [Supply; 19] = [
        Supply::Goods(material::FOOD),
        Supply::Goods(material::DRINK),
        Supply::Goods(material::SUNROOT_SEED),
        Supply::Goods(material::DIMCAP_SEED),
        Supply::Goods(material::GOLDGRAIN_SEED),
        Supply::Goods(material::FLAX_SEED),
        Supply::Goods(material::HOPVINE_SEED),
        Supply::Goods(material::MIRECAP_SEED),
        Supply::Goods(material::PALEMALT_SEED),
        Supply::Goods(material::SILKCAP_SEED),
        Supply::Goods(material::WOOD),
        Supply::Goods(material::STONE),
        Supply::Goods(material::COPPER_BAR),
        Supply::Goods(material::IRON_BAR),
        Supply::Item(ItemKind::Pick),
        Supply::Item(ItemKind::Axe),
        Supply::Tame(Species::Fernstag),
        Supply::Tame(Species::Burrowhop),
        Supply::Tame(Species::Tuskhog),
    ];

    /// Points for one unit.
    pub fn cost(self) -> u32 {
        match self {
            Supply::Goods(
                material::SUNROOT_SEED
                | material::DIMCAP_SEED
                | material::GOLDGRAIN_SEED
                | material::FLAX_SEED
                | material::HOPVINE_SEED
                | material::MIRECAP_SEED
                | material::PALEMALT_SEED
                | material::SILKCAP_SEED,
            ) => 2,
            Supply::Goods(material::COPPER_BAR | material::IRON_BAR) => 5,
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
            Supply::Goods(
                material::GOLDGRAIN_SEED
                | material::FLAX_SEED
                | material::HOPVINE_SEED
                | material::MIRECAP_SEED
                | material::PALEMALT_SEED
                | material::SILKCAP_SEED,
            ) => START_TRIAL_SEEDS,
            Supply::Item(_) => START_TOOLS,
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
    /// How hard the storyteller pushes.
    pub difficulty: sim::Difficulty,
    /// Siege digging the player picked; none follows the difficulty.
    pub siege_dig: Option<sim::SiegeDig>,
}

/// The next siege digging pick: the storyteller's own, then each mode.
pub fn next_siege_dig(now: Option<sim::SiegeDig>) -> Option<sim::SiegeDig> {
    match now {
        None => Some(sim::SiegeDig::Off),
        Some(sim::SiegeDig::Off) => Some(sim::SiegeDig::Level),
        Some(sim::SiegeDig::Level) => Some(sim::SiegeDig::Full),
        Some(sim::SiegeDig::Full) => None,
    }
}

/// The siege digging line of the founding screen.
pub fn siege_dig_label(plan: &Plan) -> String {
    match plan.siege_dig {
        Some(m) => format!("Siege digging: {}", m.name()),
        None => format!(
            "Siege digging: {} (storyteller)",
            plan.difficulty.siege_dig().name()
        ),
    }
}

/// Points the founders cost: nothing up to [`FREE_FOUNDERS`], then
/// [`CITIZEN_COST`] each.
pub fn founders_cost(count: usize) -> u32 {
    count.saturating_sub(FREE_FOUNDERS) as u32 * CITIZEN_COST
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
            difficulty: sim::Difficulty::Standard,
            siege_dig: None,
        }
    }

    pub fn supplies(&self) -> impl Iterator<Item = (Supply, u16)> + '_ {
        Supply::ALL.into_iter().zip(self.amounts)
    }

    pub fn spent(&self) -> u32 {
        founders_cost(self.founders.len())
            + self
                .supplies()
                .map(|(s, n)| s.cost() * u32::from(n))
                .sum::<u32>()
    }

    pub fn left(&self) -> u32 {
        BUDGET.saturating_sub(self.spent())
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
            Some("Nobody to draw from this realm")
        } else {
            None
        }
    }
}

/// Realms founders may come from: every faction but the goblin warrens.
pub fn realms(atlas: &Atlas) -> Vec<usize> {
    (0..atlas.factions.len())
        .filter(|&f| !atlas.factions[f].is_warren())
        .collect()
}

/// Draws `count` founders at random from the adults living in the
/// faction's towns, keeping households together. Never its ruler or a
/// demon. The same `site_seed` and `draw` give the same people.
pub fn draw(
    people: &Register,
    faction: &Faction,
    count: usize,
    site_seed: u64,
    draw: u32,
) -> Vec<PersonId> {
    let mut rng = Rng::mixed(site_seed ^ DRAW_SALT ^ u64::from(draw).rotate_left(32));
    people.party_from(&faction.towns, faction.ruler.as_slice(), count, &mut rng)
}

/// What the founders table says of one person: name, age, best skill.
pub fn founder_cells(people: &Register, id: PersonId) -> [String; 3] {
    let p = people.get(id);
    let skill = people
        .top_skill(id)
        .and_then(|(labor, level)| {
            let &(_, name) = LABORS.iter().find(|&&(l, _)| l == labor)?;
            Some(format!("{name} {level}"))
        })
        .unwrap_or_default();
    [p.name().to_string(), p.age(people.year).to_string(), skill]
}

/// What hovering a founder says: their sex and folk, as in "Woman, Dwarf".
pub fn founder_tip(people: &Register, id: PersonId) -> String {
    let p = people.get(id);
    let sex = match p.sex {
        Sex::Female => "Woman",
        Sex::Male => "Man",
    };
    format!("{sex}, {}", p.folk.name())
}

/// The tip for the founder row under the pointer, none when it is off the
/// rows or on an empty one.
fn tip_for(people: &Register, founders: &[PersonId], row: Option<usize>) -> String {
    row.and_then(|i| founders.get(i))
        .map_or(String::new(), |&id| founder_tip(people, id))
}

/// One line of the drawn list: name, age and best skill.
#[cfg(test)]
pub fn person_line(people: &Register, id: PersonId) -> String {
    let [name, age, skill] = founder_cells(people, id);
    if skill.is_empty() {
        format!("{name}, {age}")
    } else {
        format!("{name}, {age}, {skill}")
    }
}

/// Which realm and how many founders, and which draw of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Drawing {
    /// Index into the atlas's factions.
    faction: usize,
    count: usize,
    again: u32,
}

fn founders_of(atlas: &Atlas, drawing: Drawing, site_seed: u64) -> Vec<PersonId> {
    atlas
        .factions
        .get(drawing.faction)
        .map_or(Vec::new(), |faction| {
            draw(
                &atlas.people,
                faction,
                drawing.count,
                site_seed,
                drawing.again,
            )
        })
}

#[derive(Resource)]
pub struct Founding {
    pub at: (u32, u32),
    pub chunks: i32,
    /// The square's corner in the region, in chunks.
    pub corner: (i32, i32),
    pub plan: Plan,
    standard: (Plan, Drawing),
    realms: Vec<usize>,
    drawing: Drawing,
    site_seed: u64,
    status: String,
}

/// What a press on the founding screen asks the screen to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Stay,
    Back,
    Found,
}

impl Founding {
    pub fn new(chosen: &Chosen, at: (u32, u32), corner: (i32, i32), chunks: i32) -> Founding {
        Founding {
            corner,
            ..Founding::start(&chosen.atlas, at, chunks)
        }
    }

    fn start(atlas: &Atlas, at: (u32, u32), chunks: i32) -> Founding {
        let site_seed = atlas.site_seed(at.0, at.1);
        let realms = realms(atlas);
        let drawing = Drawing {
            faction: realms.first().copied().unwrap_or(0),
            count: START_CITIZENS as usize,
            again: 0,
        };
        let mut plan = Plan::standard(&atlas.people, site_seed);
        plan.founders = founders_of(atlas, drawing, site_seed);
        Founding {
            at,
            chunks,
            corner: sim::middle_corner(chunks),
            standard: (plan.clone(), drawing),
            plan,
            realms,
            drawing,
            site_seed,
            status: String::new(),
        }
    }

    fn redraw(&mut self, atlas: &Atlas) {
        self.plan.founders = founders_of(atlas, self.drawing, self.site_seed);
    }

    /// Does what a press asks, and says where the screen goes next.
    fn apply(&mut self, atlas: &Atlas, pick: Pick) -> Next {
        self.status.clear();
        match pick {
            Pick::Realm(i) => {
                if let Some(&faction) = self.realms.get(i) {
                    self.drawing = Drawing {
                        faction,
                        again: 0,
                        ..self.drawing
                    };
                    self.redraw(atlas);
                }
            }
            Pick::FewerFounders => {
                if self.drawing.count > MIN_FOUNDERS {
                    self.drawing.count -= 1;
                    self.redraw(atlas);
                }
            }
            Pick::MoreFounders => self.more_founders(atlas),
            Pick::CycleDifficulty => self.plan.difficulty = self.plan.difficulty.next(),
            Pick::CycleSiegeDig => self.plan.siege_dig = next_siege_dig(self.plan.siege_dig),
            Pick::DrawAgain => {
                self.drawing.again += 1;
                self.redraw(atlas);
            }
            Pick::Fewer(i) => self.plan.fewer(i),
            Pick::More(i) => self.plan.more(i),
            Pick::Standard => {
                self.plan = self.standard.0.clone();
                self.drawing = self.standard.1;
            }
            Pick::Back => return Next::Back,
            Pick::Found => {
                if let Some(problem) = self.plan.problem() {
                    problem.clone_into(&mut self.status);
                } else {
                    return Next::Found;
                }
            }
        }
        Next::Stay
    }

    fn more_founders(&mut self, atlas: &Atlas) {
        if self.drawing.count >= MAX_FOUNDERS {
            self.status = format!("No more than {MAX_FOUNDERS} founders");
        } else if founders_cost(self.drawing.count + 1)
            > self.plan.left() + founders_cost(self.plan.founders.len())
        {
            self.status = "Not enough points left".to_owned();
        } else {
            self.drawing.count += 1;
            self.redraw(atlas);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// The nth of the realms.
    Realm(usize),
    FewerFounders,
    MoreFounders,
    DrawAgain,
    CycleDifficulty,
    CycleSiegeDig,
    Fewer(usize),
    More(usize),
    Found,
    Standard,
    Back,
}

#[derive(Component)]
struct PickButton(Pick);

#[derive(Component)]
struct RealmText(usize);

/// The scrolling box the realm rows sit in.
#[derive(Component)]
struct RealmList;

/// The scrolling box the founders drawn sit in.
#[derive(Component)]
struct DrawnList;

/// The scrolling box the supplies sit in.
#[derive(Component)]
struct SupplyList;

#[derive(Component)]
struct DrawnText(usize, usize);

#[derive(Component)]
struct SupplyText(usize);

/// A row of the drawn list, hovered to see who it is.
#[derive(Component)]
struct FounderRow(usize);

/// Where the hovered founder's tip shows, beside the founder count.
#[derive(Component)]
struct FounderTip;

#[derive(Component)]
enum Line {
    Name,
    Points,
    Count,
    Difficulty,
    SiegeDig,
    Status,
}

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Founding), open)
        .add_systems(
            Update,
            (keys, click, show, tip)
                .chain()
                .run_if(in_state(Screen::Founding)),
        );
}

/// A button whose words are rewritten by `show`; `marker` tags the words.
fn shown_button(commands: &mut Commands, tag: Pick, marker: impl Component, width: f32) -> Entity {
    let b = button(commands, "", PickButton(tag));
    commands
        .entity(b)
        .despawn_children()
        .insert(Node {
            width: Val::Px(width),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
            ..default()
        })
        .with_child((screen::label("", Size::Body.px()), marker));
    b
}

/// One supply: its two buttons and the longest name, amount and cost.
const SUPPLY_WIDTH: f32 = 370.0;
/// The height a realm in the list needs with the gap under it.
const REALM_ROW: f32 = 32.0;
pub(crate) const FOUNDER_COLUMNS: [f32; 3] = [200.0, 50.0, 120.0];

fn open(mut commands: Commands, chosen: Res<Chosen>) {
    let title = format!("Found a colony in {}", chosen.atlas.name);
    let slots = screen::spawn(
        &mut commands,
        Screen::Founding,
        &title,
        Size::Title.px(),
        false,
    );
    let realm_rows: Vec<Entity> = (0..realms(&chosen.atlas).len())
        .map(|i| shown_button(&mut commands, Pick::Realm(i), RealmText(i), 420.0))
        .collect();
    let heading = commands
        .spawn(screen::label("Realm", Size::Heading.px()))
        .id();
    let realms = scroll::spawn(
        &mut commands,
        Node {
            min_height: Val::Px(realm_rows.len().min(2) as f32 * REALM_ROW),
            ..default()
        },
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        },
        Val::Vh(25.0),
        RealmList,
    );
    commands.entity(realms.viewport).add_children(&realm_rows);
    let realm_column = squeezed_column(&mut commands, 4.0, &[heading, realms.wrapper]);

    let fewer = button(&mut commands, "-", PickButton(Pick::FewerFounders));
    let more = button(&mut commands, "+", PickButton(Pick::MoreFounders));
    let count = commands.spawn((text(""), Line::Count)).id();
    let again = button(&mut commands, "Draw again", PickButton(Pick::DrawAgain));
    let tip = commands.spawn((text(""), FounderTip)).id();
    let counter = line(&mut commands, 8.0, &[fewer, more, count, again, tip]);
    let heading = commands
        .spawn(screen::label("Founders drawn", Size::Heading.px()))
        .id();
    let head = founder_head(&mut commands);
    let rows: Vec<Entity> = (0..MAX_FOUNDERS)
        .map(|i| founder_row(&mut commands, i))
        .collect();
    let list = scroll::spawn(
        &mut commands,
        squeezed(),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(2.0),
            ..default()
        },
        Val::Auto,
        DrawnList,
    );
    commands.entity(list.viewport).add_children(&rows);
    let drawn = squeezed_column(&mut commands, 2.0, &[heading, head, list.wrapper]);
    let left = squeezed_column(&mut commands, 12.0, &[realm_column, counter, drawn]);

    let supplies: Vec<Entity> = (0..Supply::ALL.len())
        .map(|i| {
            let fewer = button(&mut commands, "-", PickButton(Pick::Fewer(i)));
            let more = button(&mut commands, "+", PickButton(Pick::More(i)));
            let label = commands.spawn((text(""), SupplyText(i))).id();
            let row = line(&mut commands, 6.0, &[fewer, more, label]);
            commands
                .entity(row)
                .entry::<Node>()
                .and_modify(|mut node| node.width = Val::Px(SUPPLY_WIDTH));
            row
        })
        .collect();
    let heading = commands
        .spawn(screen::label("Supplies", Size::Heading.px()))
        .id();
    let list = scroll::spawn(
        &mut commands,
        squeezed(),
        Node {
            flex_wrap: FlexWrap::Wrap,
            align_content: AlignContent::FlexStart,
            column_gap: Val::Px(12.0),
            row_gap: Val::Px(4.0),
            ..default()
        },
        Val::Auto,
        SupplyList,
    );
    commands.entity(list.viewport).add_children(&supplies);
    let right = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            ..default()
        })
        .add_children(&[heading, list.wrapper])
        .id();
    let body = commands
        .spawn(Node {
            column_gap: Val::Px(40.0),
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_height: Val::Px(0.0),
            ..default()
        })
        .add_children(&[left, right])
        .id();

    let standard = button(&mut commands, "Default", PickButton(Pick::Standard));
    let difficulty = shown_button(
        &mut commands,
        Pick::CycleDifficulty,
        Line::Difficulty,
        260.0,
    );
    let siege_dig = shown_button(&mut commands, Pick::CycleSiegeDig, Line::SiegeDig, 310.0);
    let settings = line(&mut commands, 8.0, &[difficulty, siege_dig, standard]);
    let name = commands.spawn((text(""), Line::Name)).id();
    let points = commands.spawn((text(""), Line::Points)).id();
    let top = line(&mut commands, 40.0, &[name, points]);
    let status = commands.spawn((text(""), Line::Status)).id();
    screen::fill(&mut commands, slots.form, &[top, body, settings, status]);
    let found = screen::primary(&mut commands, "Found the colony", PickButton(Pick::Found));
    let back = button(&mut commands, "Back", PickButton(Pick::Back));
    screen::fill(&mut commands, slots.primary, &[found]);
    screen::fill(&mut commands, slots.back, &[back]);
}

/// A node that gives up height when the window is short of it.
fn squeezed() -> Node {
    Node {
        min_height: Val::Px(0.0),
        ..default()
    }
}

fn squeezed_column(commands: &mut Commands, gap: f32, children: &[Entity]) -> Entity {
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(gap),
            ..squeezed()
        })
        .add_children(children)
        .id()
}

fn founder_head(commands: &mut Commands) -> Entity {
    let cells: Vec<Entity> = ["Name", "Age", "Best skill"]
        .iter()
        .zip(FOUNDER_COLUMNS)
        .map(|(title, width)| screen::grid_cell(commands, title, width, theme::DIM))
        .collect();
    commands
        .spawn(Node {
            padding: UiRect::axes(Val::Px(theme::PAD_X), Val::Px(1.0)),
            ..default()
        })
        .add_children(&cells)
        .id()
}

fn founder_row(commands: &mut Commands, i: usize) -> Entity {
    let cells: Vec<Entity> = FOUNDER_COLUMNS
        .iter()
        .enumerate()
        .map(|(col, &width)| {
            commands
                .spawn(Node {
                    width: Val::Px(width),
                    overflow: Overflow::clip(),
                    ..default()
                })
                .with_child((text(""), DrawnText(i, col)))
                .id()
        })
        .collect();
    commands
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(theme::PAD_X), Val::Px(1.0)),
                ..default()
            },
            Hovered::default(),
            FounderRow(i),
        ))
        .add_children(&cells)
        .id()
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
            Pick::Realm(i) => founding.realms.get(i) == Some(&founding.drawing.faction),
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
    match f.apply(&chosen.atlas, picked) {
        Next::Stay => {}
        Next::Back => {
            commands.insert_resource(Picking::placed(f.at, f.corner, f.chunks));
            next.set(Screen::Site);
        }
        Next::Found => {
            let colony = saves::free_colony(&chosen.dir, f.plan.name.trim());
            let founded = site_sim_at(&chosen.atlas, f.at, f.corner, f.chunks, &f.plan);
            let mut sim = match founded {
                Ok(sim) => sim.in_dir(chosen.dir.clone(), &colony),
                Err(why) => {
                    why.clone_into(&mut f.status);
                    return;
                }
            };
            begin(&mut sim);
            if let Err(e) = sim.autosave() {
                f.status = format!("Could not save the new colony: {e}");
                return;
            }
            commands.insert_resource(sim);
            commands.insert_resource(FirstRun);
            next.set(Screen::Playing);
        }
    }
}

/// Marks the arrival of a new colony, so the screen opens on the Needs
/// panel once. A loaded save never has it.
#[derive(Resource)]
pub struct FirstRun;

/// A new colony starts on Advisor and paused, so the player looks first.
pub fn begin(sim: &mut crate::Sim) {
    sim.world.submit(sim::Command::SetAutoPreset {
        preset: sim::Preset::Advisor,
    });
    sim.world.apply_pending();
    sim.paused = true;
}

/// Says who the hovered founder is.
fn tip(
    chosen: Res<Chosen>,
    founding: Res<Founding>,
    rows: Query<(&Hovered, &FounderRow)>,
    mut said: Query<&mut Text, With<FounderTip>>,
) {
    let row = rows.iter().find(|(h, _)| h.get()).map(|(_, r)| r.0);
    let words = tip_for(&chosen.atlas.people, &founding.plan.founders, row);
    for mut text in &mut said {
        if text.0 != words {
            text.0.clone_from(&words);
        }
    }
}

type NotSupply = (Without<SupplyText>, Without<Line>);
type Others = (Without<SupplyText>, Without<DrawnText>, Without<Line>);

fn show(
    chosen: Res<Chosen>,
    founding: Res<Founding>,
    mut realm_text: Query<(&RealmText, &mut Text), Others>,
    mut drawn_text: Query<(&DrawnText, &mut Text), NotSupply>,
    mut supply_text: Query<(&SupplyText, &mut Text), Without<Line>>,
    mut lines: Query<(&Line, &mut Text)>,
    mut rows: Query<(&FounderRow, &mut Node)>,
) {
    if !founding.is_changed() {
        return;
    }
    let atlas = &chosen.atlas;
    let people = &atlas.people;
    let f = &*founding;
    for (row, mut text) in &mut realm_text {
        text.0 = f
            .realms
            .get(row.0)
            .map_or(String::new(), |&i| realm_line(&atlas.factions[i]));
    }
    for (row, mut text) in &mut drawn_text {
        text.0 = f.plan.founders.get(row.0).map_or(String::new(), |&id| {
            let [name, age, skill] = founder_cells(people, id);
            [name, age, skill][row.1].clone()
        });
    }
    for (row, mut node) in &mut rows {
        node.display = if row.0 < f.plan.founders.len() {
            Display::Flex
        } else {
            Display::None
        };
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
    for (line, mut text) in &mut lines {
        text.0 = match line {
            Line::Name => format!("Name: {}_", f.plan.name),
            Line::Points => format!(
                "Points left: {} of {BUDGET}   Founders are free up to {FREE_FOUNDERS}, then {CITIZEN_COST} each, up to {MAX_FOUNDERS}",
                f.plan.left()
            ),
            Line::Count => format!("Founders: {}", f.plan.founders.len()),
            Line::Difficulty => format!("Storyteller: {}", f.plan.difficulty.name()),
            Line::SiegeDig => siege_dig_label(&f.plan),
            Line::Status => f.status.clone(),
        };
    }
}

fn realm_line(faction: &Faction) -> String {
    format!(
        "{}, {}, {} towns",
        faction.name,
        faction.folk.name(),
        faction.towns.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atlas() -> Atlas {
        Atlas::generate(5, 65)
    }

    fn site(atlas: &Atlas) -> (u32, u32) {
        crate::site::start(atlas)
    }

    #[test]
    fn founders_are_free_to_seven_then_a_hundred_each() {
        for n in 0..=FREE_FOUNDERS {
            assert_eq!(founders_cost(n), 0, "{n}");
        }
        assert_eq!(founders_cost(8), 100);
        assert_eq!(founders_cost(MAX_FOUNDERS), 500);
        let mut plan = Plan::standard(&Register::lineage(6, 6), 42);
        assert_eq!(plan.founders.len(), START_CITIZENS as usize);
        assert_eq!(
            plan.spent(),
            150 + 150 + 2 * 20 * 2 + 2 * 2 * 20 + 6 * 5 * 2
        );
        plan.founders = (0..10).collect();
        assert_eq!(plan.spent(), 300 + 520);
        assert_eq!(plan.left(), BUDGET - 820);
    }

    #[test]
    fn the_standard_plan_is_within_budget_and_set_by_the_site() {
        let people = Register::lineage(6, 6);
        let plan = Plan::standard(&people, 42);
        for &id in &plan.founders {
            let p = people.get(id);
            assert!(p.alive() && p.age(people.year) >= p.folk.adult_age());
        }
        assert_eq!(plan, Plan::standard(&people, 42));
        for kind in [ItemKind::Pick, ItemKind::Axe] {
            let n = plan.supplies().find(|&(s, _)| s == Supply::Item(kind));
            assert_eq!(n.map(|(_, n)| n), Some(START_TOOLS), "{kind:?}");
        }
        assert_ne!(plan.founders, Plan::standard(&people, 43).founders);
        assert_eq!(plan.problem(), None);
    }

    #[test]
    fn every_crop_has_seed_in_the_standard_plan() {
        let plan = Plan::standard(&Register::lineage(6, 6), 42);
        for kind in sim::CropKind::ALL {
            let n = plan
                .supplies()
                .find(|&(s, _)| s == Supply::Goods(kind.seed()))
                .map(|(_, n)| n);
            assert!(n.is_some_and(|n| n > 0), "{kind:?}");
        }
        let amount = |m| Supply::Goods(m).default_amount();
        assert_eq!(amount(material::SUNROOT_SEED), START_SEEDS);
        assert_eq!(amount(material::FLAX_SEED), START_TRIAL_SEEDS);
    }

    #[test]
    fn drawn_founders_come_from_the_chosen_realm_and_never_rule_or_are_demons() {
        let atlas = atlas();
        let year = atlas.people.year;
        for f in realms(&atlas) {
            let faction = &atlas.factions[f];
            for count in [1, 7, 12] {
                for again in 0..4 {
                    let drawn = draw(&atlas.people, faction, count, 9, again);
                    assert!(!drawn.is_empty() && drawn.len() <= count);
                    for id in drawn {
                        let p = atlas.people.get(id);
                        assert!(matches!(p.home, sim::Home::Town(t) if faction.towns.contains(&t)));
                        assert!(Some(id) != faction.ruler && !p.demon && p.alive());
                        assert!(p.age(year) >= p.folk.adult_age());
                    }
                }
            }
        }
    }

    #[test]
    fn realms_leave_out_goblin_warrens() {
        let atlas = (1..40)
            .map(|s| Atlas::generate(s, 65))
            .find(|a| a.factions.iter().any(Faction::is_warren))
            .expect("a world with warrens");
        let all = realms(&atlas);
        assert!(!all.is_empty() && all.len() < atlas.factions.len());
        assert!(all.iter().all(|&f| !atlas.factions[f].is_warren()));
    }

    #[test]
    fn a_ruler_is_left_out_even_when_asked_for_everyone() {
        let atlas = atlas();
        let faction = &atlas.factions[0];
        let ruler = faction.ruler.expect("a ruler");
        let all = draw(&atlas.people, faction, 10_000, 1, 0);
        assert!(all.len() > 3, "{}", all.len());
        assert!(!all.contains(&ruler));
        assert!(all.iter().all(|&id| !atlas.people.get(id).demon));
    }

    #[test]
    fn a_draw_is_the_same_for_the_same_seed_and_changes_with_draw_again() {
        let atlas = atlas();
        let faction = &atlas.factions[0];
        let a = draw(&atlas.people, faction, 7, 11, 0);
        assert_eq!(a, draw(&atlas.people, faction, 7, 11, 0));
        assert_ne!(a, draw(&atlas.people, faction, 7, 12, 0));
        assert_ne!(a, draw(&atlas.people, faction, 7, 11, 1));
        let one = Founding::start(&atlas, site(&atlas), 4);
        assert_eq!(one.plan, Founding::start(&atlas, site(&atlas), 4).plan);
    }

    #[test]
    fn couples_are_drawn_together_where_they_fit() {
        let atlas = atlas();
        let faction = &atlas.factions[0];
        let drawn = draw(&atlas.people, faction, 8, 3, 0);
        for &id in &drawn {
            if let Some(partner) = atlas.people.get(id).partner
                && drawn.len() < 8
            {
                assert!(drawn.contains(&partner));
            }
        }
        assert!(drawn.len() <= 8);
    }

    #[test]
    fn the_screen_starts_with_seven_free_founders_from_the_first_realm() {
        let atlas = atlas();
        let f = Founding::start(&atlas, site(&atlas), 4);
        assert_eq!(f.plan.founders.len(), START_CITIZENS as usize);
        assert_eq!(f.drawing.faction, f.realms[0]);
        assert_eq!(
            f.plan.spent(),
            150 + 150 + 2 * 20 * 2 + 2 * 2 * 20 + 6 * 5 * 2
        );
        assert_eq!(f.plan.problem(), None);
    }

    #[test]
    fn choosing_a_realm_redraws_from_it_and_draw_again_rerolls() {
        let atlas = atlas();
        let mut f = Founding::start(&atlas, site(&atlas), 4);
        let first = f.plan.founders.clone();
        assert_eq!(f.apply(&atlas, Pick::DrawAgain), Next::Stay);
        assert_ne!(f.plan.founders, first);
        assert_eq!(f.plan.founders.len(), 7);
        assert!(f.realms.len() >= 2);
        f.apply(&atlas, Pick::Realm(1));
        let faction = &atlas.factions[f.realms[1]];
        assert_eq!(f.drawing.faction, f.realms[1]);
        assert_eq!(f.drawing.again, 0);
        for &id in &f.plan.founders {
            let home = atlas.people.get(id).home;
            assert!(matches!(home, sim::Home::Town(t) if faction.towns.contains(&t)));
        }
        f.apply(&atlas, Pick::Standard);
        assert_eq!(f.plan.founders, first);
        assert_eq!(f.drawing.again, 0);
        assert_eq!(f.drawing.faction, f.realms[0]);
    }

    #[test]
    fn the_count_runs_from_one_to_twelve_and_the_eighth_costs_points() {
        let atlas = atlas();
        let mut f = Founding::start(&atlas, site(&atlas), 4);
        for _ in 0..10 {
            f.apply(&atlas, Pick::FewerFounders);
        }
        assert_eq!(f.plan.founders.len(), MIN_FOUNDERS);
        assert_eq!(f.plan.problem(), None);
        for _ in 0..20 {
            f.apply(&atlas, Pick::MoreFounders);
        }
        assert_eq!(f.plan.founders.len(), MAX_FOUNDERS);
        assert_eq!(f.status, "No more than 12 founders");
        assert_eq!(f.plan.spent(), 500 + 150 + 150 + 80 + 80 + 60);
        f.apply(&atlas, Pick::FewerFounders);
        assert_eq!(f.plan.founders.len(), 11);
    }

    #[test]
    fn more_founders_stop_when_the_points_run_out() {
        let atlas = atlas();
        let mut f = Founding::start(&atlas, site(&atlas), 4);
        f.plan.amounts = [0; Supply::ALL.len()];
        f.plan.amounts[0] = (BUDGET - 50) as u16;
        f.apply(&atlas, Pick::MoreFounders);
        assert_eq!(f.plan.founders.len(), 7);
        assert_eq!(f.status, "Not enough points left");
        f.plan.amounts[0] = (BUDGET - 100) as u16;
        f.apply(&atlas, Pick::MoreFounders);
        assert_eq!(f.plan.founders.len(), 8);
        assert_eq!(f.plan.left(), 0);
    }

    #[test]
    fn found_and_back_report_where_to_go() {
        let atlas = atlas();
        let mut f = Founding::start(&atlas, site(&atlas), 4);
        assert_eq!(f.apply(&atlas, Pick::Found), Next::Found);
        f.plan.name.clear();
        assert_eq!(f.apply(&atlas, Pick::Found), Next::Stay);
        assert_eq!(f.status, "Name the colony");
        assert_eq!(f.apply(&atlas, Pick::Back), Next::Back);
        f.plan.name = "Hold".into();
        f.plan.founders.clear();
        assert_eq!(f.apply(&atlas, Pick::Found), Next::Stay);
        assert_eq!(f.status, "Nobody to draw from this realm");
    }

    #[test]
    fn a_founder_tip_names_sex_and_folk() {
        let atlas = atlas();
        let ids = draw(&atlas.people, &atlas.factions[0], 12, 1, 0);
        let mut seen = std::collections::HashSet::new();
        for &id in &ids {
            let p = atlas.people.get(id);
            let sex = if p.sex == Sex::Female { "Woman" } else { "Man" };
            let tip = founder_tip(&atlas.people, id);
            assert_eq!(tip, format!("{sex}, {}", p.folk.name()));
            seen.insert(sex);
        }
        assert_eq!(seen.len(), 2, "twelve founders include both sexes");
    }

    #[test]
    fn the_tip_follows_the_hovered_row_and_is_empty_elsewhere() {
        let atlas = atlas();
        let ids = draw(&atlas.people, &atlas.factions[0], 3, 1, 0);
        let people = &atlas.people;
        assert_eq!(tip_for(people, &ids, Some(0)), founder_tip(people, ids[0]));
        assert_eq!(tip_for(people, &ids, Some(2)), founder_tip(people, ids[2]));
        assert_eq!(tip_for(people, &ids, Some(3)), "");
        assert_eq!(tip_for(people, &ids, None), "");
    }

    #[test]
    fn a_drawn_line_shows_name_age_and_top_skill() {
        let atlas = atlas();
        let id = draw(&atlas.people, &atlas.factions[0], 1, 1, 0)[0];
        let p = atlas.people.get(id);
        let line = person_line(&atlas.people, id);
        assert!(line.starts_with(&format!("{}, {}, ", p.name(), p.age(atlas.people.year))));
        let (labor, level) = atlas.people.top_skill(id).unwrap();
        let name = LABORS.iter().find(|&&(l, _)| l == labor).unwrap().1;
        assert!(line.ends_with(&format!("{name} {level}")), "{line}");
    }

    #[test]
    fn every_action_of_the_screen_has_a_button_to_click() {
        let atlas = atlas();
        let want_realms = realms(&atlas).len();
        let mut app = App::new();
        app.insert_resource(Chosen {
            dir: std::env::temp_dir(),
            atlas,
        });
        app.add_systems(Startup, open);
        app.update();
        let picks: Vec<Pick> = app
            .world_mut()
            .query::<&PickButton>()
            .iter(app.world())
            .map(|b| b.0)
            .collect();
        let mut want = vec![
            Pick::FewerFounders,
            Pick::MoreFounders,
            Pick::DrawAgain,
            Pick::CycleDifficulty,
            Pick::CycleSiegeDig,
            Pick::Found,
            Pick::Standard,
            Pick::Back,
        ];
        want.extend((0..want_realms).map(Pick::Realm));
        for i in 0..Supply::ALL.len() {
            want.push(Pick::Fewer(i));
            want.push(Pick::More(i));
        }
        for pick in want {
            assert!(picks.contains(&pick), "{pick:?} has no button");
        }
        assert_eq!(picks.len(), 8 + want_realms + 2 * Supply::ALL.len());
    }

    #[test]
    fn the_realm_list_scrolls() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Chosen {
            dir: std::path::PathBuf::from("w"),
            atlas: atlas(),
        });
        world.run_system_once(open).unwrap();
        let mut lists = world.query_filtered::<Entity, With<RealmList>>();
        let list = lists.single(&world).unwrap();
        crate::scroll::assert_has_bar(&mut world, list);
        let rows = world.get::<Children>(list).unwrap().len();
        assert_eq!(rows, realms(&atlas()).len(), "every realm is in the list");
    }
}

#[cfg(test)]
mod siege_dig_tests {
    use super::*;

    #[test]
    fn the_pick_cycles_through_the_storyteller_then_each_mode() {
        let mut now = None;
        let mut seen = Vec::new();
        for _ in 0..4 {
            now = next_siege_dig(now);
            seen.push(now);
        }
        assert_eq!(
            seen,
            [
                Some(sim::SiegeDig::Off),
                Some(sim::SiegeDig::Level),
                Some(sim::SiegeDig::Full),
                None
            ]
        );
    }

    #[test]
    fn the_label_names_the_pick_or_what_the_storyteller_gives() {
        let people = Register::default();
        let mut plan = Plan::standard(&people, 1);
        assert_eq!(plan.siege_dig, None);
        assert_eq!(siege_dig_label(&plan), "Siege digging: Level (storyteller)");
        plan.difficulty = sim::Difficulty::Harsh;
        assert_eq!(siege_dig_label(&plan), "Siege digging: Full (storyteller)");
        plan.siege_dig = Some(sim::SiegeDig::Off);
        assert_eq!(siege_dig_label(&plan), "Siege digging: Off");
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::ui::scroll_layout_tests::{every_size, frames, point, rect, to_the_end, windowless};

    /// Every button the player can press on the screen, and where it is.
    fn buttons(app: &mut App) -> Vec<(Pick, Rect)> {
        let all: Vec<(Entity, Pick)> = app
            .world_mut()
            .query::<(Entity, &PickButton)>()
            .iter(app.world())
            .map(|(e, b)| (e, b.0))
            .collect();
        all.into_iter().map(|(e, p)| (p, rect(app, e))).collect()
    }

    fn one<M: Component>(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<M>>()
            .single(app.world())
            .unwrap()
    }

    fn within(r: Rect, room: Rect) -> bool {
        // A list's content shifts by two pixels with how far it is scrolled.
        r.min.cmpge(room.min - 2.0).all() && r.max.cmple(room.max + 2.0).all()
    }

    #[test]
    fn the_buttons_stay_in_the_window_and_every_row_can_be_scrolled_to() {
        let few = Atlas::generate(5, 65);
        let mut many = few.clone();
        let realm = many.factions[realms(&few)[0]].clone();
        while realms(&many).len() < 12 {
            many.factions.push(realm.clone());
        }
        for atlas in [few, many] {
            check_every_size(&atlas);
        }
    }

    fn check_every_size(atlas: &Atlas) {
        let at = crate::site::start(atlas);
        let count = realms(atlas).len();
        // The last is a full screen laptop window.
        for (win, ui) in every_size().chain([((1512, 836), 100)]) {
            let on = format!("{win:?} at {ui}%, {count} realms");
            let size = Vec2::new(win.0 as f32, win.1 as f32);
            let mut app = windowless(win, Screen::Founding);
            let chosen = Chosen {
                dir: std::env::temp_dir(),
                atlas: atlas.clone(),
            };
            let mut founding = Founding::new(&chosen, at, (0, 0), 4);
            founding.drawing.count = MAX_FOUNDERS;
            founding.redraw(&chosen.atlas);
            app.insert_resource(chosen);
            app.insert_resource(founding);
            app.insert_resource(UiScale(screen::fit_scale(size, ui as f32 / 100.0)));
            app.finish();
            app.cleanup();
            frames(&mut app, 8);

            let window = Rect::from_corners(Vec2::ZERO, size);
            let (realm_list, drawn, supplies) = (
                one::<RealmList>(&mut app),
                one::<DrawnList>(&mut app),
                one::<SupplyList>(&mut app),
            );
            let all = buttons(&mut app);
            let fixed: Vec<(Pick, Rect)> = all
                .iter()
                .copied()
                .filter(|(p, _)| !matches!(p, Pick::Realm(_) | Pick::Fewer(_) | Pick::More(_)))
                .collect();
            assert_eq!(fixed.len(), 8);
            let lists = [realm_list, drawn, supplies].map(|list| rect(&app, list));
            for (i, (pick, r)) in fixed.iter().enumerate() {
                assert!(within(*r, window), "{on}: {pick:?} {r:?} is in the window");
                for list in lists {
                    assert!(
                        r.intersect(list).is_empty(),
                        "{on}: {pick:?} {r:?}, {list:?}"
                    );
                }
                for (other, o) in &fixed[i + 1..] {
                    assert!(r.intersect(*o).is_empty(), "{on}: {pick:?} over {other:?}");
                }
            }
            let heights = lists.map(|r| r.height());
            for (list, least) in [realm_list, drawn, supplies]
                .into_iter()
                .zip([60.0, 90.0, 150.0])
            {
                let node = app.world().get::<ComputedNode>(list).unwrap();
                let least = node.content_size().y.min(least);
                let tall = node.size().y;
                assert!(
                    tall >= least,
                    "{on}: {tall} of {heights:?} shows a few rows"
                );
            }

            for list in [realm_list, drawn, supplies] {
                let middle = rect(&app, list).center();
                point(&mut app, middle);
                to_the_end(&mut app, list);
                let last = *app.world().get::<Children>(list).unwrap().last().unwrap();
                let (last, room) = (rect(&app, last), rect(&app, list));
                assert!(within(last, room), "{on}: {last:?} in {room:?}");
            }
            if win == (1512, 836) {
                let tops = buttons(&mut app);
                let beside = tops.iter().find(|(p, _)| *p == Pick::More(1)).unwrap().1;
                let first = tops.iter().find(|(p, _)| *p == Pick::More(0)).unwrap().1;
                assert_eq!(first.min.y, beside.min.y, "{on}: two columns of supplies");
            }
        }
    }
}
