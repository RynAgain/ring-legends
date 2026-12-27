//! Watching a world's history run: the year, the map as towns rise and the
//! latest events, with a way to stop at the current year and go on to pick
//! a site. The history is the same one an instant world gets (see 14).

use crate::legends::names_of_atlas;
use crate::newworld::{MAP_PX, preview_settled};
use crate::site::Chosen;
use crate::ui::screen::{self, button, text};
use crate::ui::theme::Size;
use crate::{Screen, button_color, worlds};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use sim::{Atlas, Folk, GRAPHED_FOLK, Worldgen, plain};

/// Years the history runs for each second of watching at the slowest
/// speed: 250 years in ten minutes.
pub const YEARS_PER_SECOND: f32 = 250.0 / 600.0;
/// Multiples of the slowest speed, slowest first.
pub const SPEEDS: [u32; 5] = [1, 2, 4, 8, 16];
/// Event lines kept on screen.
const LINES: usize = 14;
/// The most years one frame runs, so a slow frame cannot stall the screen.
const MOST_PER_FRAME: u32 = 64;

#[derive(Resource)]
pub struct Watching {
    run: Worldgen,
    length: i32,
    pub paused: bool,
    pub speed: usize,
    /// Years owed to the run, a fraction of one at most between frames.
    owed: f32,
    /// How many history records have been turned into lines.
    told: usize,
    pub lines: Vec<String>,
    /// The text needs saying again.
    dirty: bool,
    /// `Atlas::map_stamp` of the map as last drawn.
    drawn: Option<u64>,
    /// Living people of each of `GRAPHED_FOLK` at the start of each year
    /// run so far, year 0 first.
    pub counts: Vec<[u32; 6]>,
}

impl Watching {
    pub fn new(land: Atlas, history_seed: u64, length: i32) -> Watching {
        let run = Worldgen::start(land, history_seed);
        let counts = vec![run.atlas().people.living_by_folk()];
        Watching {
            run,
            counts,
            length,
            paused: false,
            speed: 0,
            owed: 0.0,
            told: 0,
            lines: Vec::new(),
            dirty: true,
            drawn: None,
        }
    }

    pub fn year(&self) -> i32 {
        self.run.year()
    }

    pub fn length(&self) -> i32 {
        self.length
    }

    pub fn done(&self) -> bool {
        self.run.year() >= self.length
    }

    pub fn atlas(&self) -> &Atlas {
        self.run.atlas()
    }

    /// The world as it is kept when the player stops now.
    pub fn settled(&self) -> Atlas {
        self.run.settled()
    }

    /// Whether anything the map shows (towns, camps, roads, borders)
    /// differs from what was drawn last; says so once per change.
    pub fn map_changed(&mut self) -> bool {
        let now = self.run.atlas().map_stamp();
        let changed = self.drawn != Some(now);
        self.drawn = Some(now);
        changed
    }

    /// Lets `seconds` of watching pass, running the years they are worth.
    pub fn advance(&mut self, seconds: f32) {
        if self.paused || self.done() {
            return;
        }
        self.owed += seconds * YEARS_PER_SECOND * SPEEDS[self.speed] as f32;
        let mut ran = 0;
        while self.owed >= 1.0 && !self.done() && ran < MOST_PER_FRAME {
            self.run.step();
            self.counts.push(self.run.atlas().people.living_by_folk());
            self.owed -= 1.0;
            ran += 1;
        }
        if ran == MOST_PER_FRAME {
            self.owed = 0.0;
        }
        if self.done() {
            self.owed = 0.0;
        }
        if ran > 0 {
            self.dirty = true;
            self.tell();
        }
    }

    fn tell(&mut self) {
        let atlas = self.run.atlas();
        let names = names_of_atlas(atlas);
        let entries = atlas.people.history.entries();
        for entry in &entries[self.told.min(entries.len())..] {
            self.lines.push(plain(&entry.sentence(&names)));
        }
        self.told = entries.len();
        let extra = self.lines.len().saturating_sub(LINES);
        self.lines.drain(..extra);
    }

    pub fn faster(&mut self) {
        self.speed = (self.speed + 1).min(SPEEDS.len() - 1);
    }

    pub fn slower(&mut self) {
        self.speed = self.speed.saturating_sub(1);
    }
}

/// Writes a finished world into its own folder, ready for the site picker.
pub fn keep(atlas: &Atlas) -> Result<Chosen, String> {
    let root = worlds::root().ok_or_else(|| "no home folder to keep worlds in".to_owned())?;
    let dir = worlds::create(&root, atlas).map_err(|e| format!("Could not make the world: {e}"))?;
    Ok(Chosen {
        dir,
        atlas: atlas.clone(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    UseNow,
    Pause,
    Slower,
    Faster,
    Back,
}

#[derive(Component)]
pub struct PickButton(pub Pick);

#[derive(Component)]
struct MapShown(Handle<Image>);

#[derive(Component)]
struct Fill;

/// Which line of text a label is, so one query can write them all.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Label {
    Year,
    Events,
    Folk(usize),
    Pause,
    Speed,
}

#[derive(Component)]
struct Status;

#[derive(Component)]
struct GraphShown(Handle<Image>);

/// Width and height of the population graph in pixels.
const GRAPH_W: u32 = 320;
const GRAPH_H: u32 = 100;
/// The line of each of `GRAPHED_FOLK` on the graph.
const FOLK_COLORS: [[u8; 3]; 6] = [
    [235, 235, 235],
    [230, 150, 50],
    [90, 210, 120],
    [170, 110, 220],
    [230, 60, 60],
    [90, 200, 220],
];

/// A line graph of each folk's living people by year, one pixel column
/// per step of `GRAPH_W` across the years so far; the tallest line
/// reaches the top.
pub fn population_graph(counts: &[[u32; 6]]) -> Vec<u8> {
    let (w, h) = (GRAPH_W as usize, GRAPH_H as usize);
    let mut out = [20u8, 20, 24, 255].repeat(w * h);
    let most = counts.iter().flatten().copied().max().unwrap_or(0).max(1) as usize;
    let last = counts.len().saturating_sub(1);
    for x in 0..w {
        let at = if last == 0 { 0 } else { x * last / (w - 1) };
        let Some(row) = counts.get(at) else {
            break;
        };
        for (i, &n) in row.iter().enumerate() {
            let y = h - 1 - n as usize * (h - 1) / most;
            let p = (y * w + x) * 4;
            out[p..p + 3].copy_from_slice(&FOLK_COLORS[i]);
        }
    }
    out
}

/// "Men 120" for a legend entry.
fn folk_legend(folk: Folk, n: u32) -> String {
    format!("{} {n}", folk.name())
}

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Watch), open)
        .add_systems(OnExit(Screen::Watch), close)
        .add_systems(
            Update,
            (advance, click, redraw)
                .chain()
                .run_if(in_state(Screen::Watch)),
        );
}

fn open(mut commands: Commands, mut images: ResMut<Assets<Image>>, run: Res<Watching>) {
    let slots = screen::spawn(
        &mut commands,
        Screen::Watch,
        "Making the history",
        Size::Title.px(),
        true,
    );
    let atlas = run.atlas();
    let mut image = crate::newworld::map_image_of(atlas.size, preview_settled(atlas));
    image.sampler = bevy::image::ImageSampler::nearest();
    let handle = images.add(image);
    let map = commands
        .spawn((
            Node {
                width: Val::Px(MAP_PX),
                height: Val::Px(MAP_PX),
                ..default()
            },
            ImageNode::new(handle.clone()),
            MapShown(handle),
        ))
        .id();
    let bar = commands
        .spawn((
            Node {
                width: Val::Px(MAP_PX),
                height: Val::Px(16.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.12, 0.14)),
        ))
        .with_child((
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.45, 0.65, 0.35)),
            Fill,
        ))
        .id();
    if let Some(preview) = slots.preview {
        screen::fill(&mut commands, preview, &[map, bar]);
    }
    let use_now = screen::primary(
        &mut commands,
        "Use this world now",
        PickButton(Pick::UseNow),
    );
    let pause = button(&mut commands, "Pause", PickButton(Pick::Pause));
    let slower = button(&mut commands, "Slower", PickButton(Pick::Slower));
    let faster = button(&mut commands, "Faster", PickButton(Pick::Faster));
    let back = button(&mut commands, "Back", PickButton(Pick::Back));
    commands
        .entity(pause)
        .despawn_children()
        .with_child((screen::label("Pause", Size::Heading.px()), Label::Pause));
    let buttons = screen::line(&mut commands, 8.0, &[pause, slower, faster]);
    let mut graph_image = bevy::image::Image::new(
        bevy::render::render_resource::Extent3d {
            width: GRAPH_W,
            height: GRAPH_H,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        population_graph(&run.counts),
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD | bevy::asset::RenderAssetUsages::MAIN_WORLD,
    );
    graph_image.sampler = bevy::image::ImageSampler::nearest();
    let graph_handle = images.add(graph_image);
    let graph = commands
        .spawn((
            Node {
                width: Val::Px(GRAPH_W as f32),
                height: Val::Px(GRAPH_H as f32),
                ..default()
            },
            ImageNode::new(graph_handle.clone()),
            GraphShown(graph_handle),
        ))
        .id();
    let legend: Vec<Entity> = GRAPHED_FOLK
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let c = FOLK_COLORS[i];
            commands
                .spawn((text(""), Label::Folk(i)))
                .insert(TextColor(Color::srgb_u8(c[0], c[1], c[2])))
                .id()
        })
        .collect();
    let legend = screen::line(&mut commands, 10.0, &legend);
    let year = commands
        .spawn((screen::label("", Size::Title.px()), Label::Year))
        .id();
    let speed = commands.spawn((text(""), Label::Speed)).id();
    let status = commands.spawn((text(""), Status)).id();
    let events = commands.spawn((text(""), Label::Events)).id();
    screen::fill(
        &mut commands,
        slots.form,
        &[year, speed, buttons, graph, legend, status, events],
    );
    screen::fill(&mut commands, slots.primary, &[use_now]);
    screen::fill(&mut commands, slots.back, &[back]);
}

fn close(mut commands: Commands) {
    commands.remove_resource::<Watching>();
}

fn advance(time: Res<Time>, mut run: ResMut<Watching>) {
    run.advance(time.delta_secs());
}

fn click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut run: ResMut<Watching>,
    mut buttons: Query<(&Hovered, &PickButton, &mut BackgroundColor)>,
    mut status: Query<&mut Text, With<Status>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let mut chosen = None;
    for (hovered, button, mut color) in &mut buttons {
        let active = button.0 == Pick::Pause && run.paused;
        *color = BackgroundColor(button_color(active, hovered.get()));
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            chosen = Some(button.0);
        }
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        chosen = Some(Pick::Back);
    }
    match chosen {
        Some(Pick::Pause) => run.paused = !run.paused,
        Some(Pick::Slower) => run.slower(),
        Some(Pick::Faster) => run.faster(),
        Some(Pick::Back) => next.set(Screen::NewWorld),
        Some(Pick::UseNow) => {
            let atlas = run.settled();
            match keep(&atlas) {
                Ok(chosen) => {
                    commands.insert_resource(chosen);
                    next.set(Screen::Site);
                }
                Err(e) => {
                    for mut text in &mut status {
                        text.0.clone_from(&e);
                    }
                }
            }
        }
        None => {}
    }
}

fn redraw(
    mut run: ResMut<Watching>,
    mut images: ResMut<Assets<Image>>,
    map: Query<&MapShown>,
    graph: Query<&GraphShown>,
    mut fill: Query<&mut Node, With<Fill>>,
    mut labels: Query<(&mut Text, &Label)>,
) {
    let mut say = |which: Label, said: String| {
        for (mut t, label) in &mut labels {
            if *label == which && t.0 != said {
                t.0.clone_from(&said);
            }
        }
    };
    if run.dirty {
        run.dirty = false;
        if run.map_changed() {
            for shown in &map {
                if let Some(mut image) = images.get_mut(&shown.0) {
                    image.data = Some(preview_settled(run.atlas()));
                }
            }
        }
        for shown in &graph {
            if let Some(mut image) = images.get_mut(&shown.0) {
                image.data = Some(population_graph(&run.counts));
            }
        }
        if let Some(now) = run.counts.last() {
            for (i, &folk) in GRAPHED_FOLK.iter().enumerate() {
                say(Label::Folk(i), folk_legend(folk, now[i]));
            }
        }
        for mut node in &mut fill {
            node.width = Val::Percent(100.0 * run.year() as f32 / run.length() as f32);
        }
        let count = |kind| {
            run.atlas()
                .settlements
                .iter()
                .filter(|s| s.kind == kind)
                .count()
        };
        let (towns, camps) = (
            count(sim::SettlementKind::Town),
            count(sim::SettlementKind::Camp),
        );
        let roads = run.atlas().roads.len();
        say(
            Label::Year,
            format!(
                "Year {} of {}, {towns} towns, {camps} camps, {roads} roads",
                run.year(),
                run.length()
            ),
        );
        say(Label::Events, run.lines.join("\n"));
    }
    let pause = if run.done() {
        "Done"
    } else if run.paused {
        "Resume"
    } else {
        "Pause"
    };
    say(Label::Pause, pause.to_owned());
    say(Label::Speed, format!("Speed {}x", SPEEDS[run.speed]));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watching() -> Watching {
        Watching::new(Atlas::generate_land(3, 65), 9, 125)
    }

    #[test]
    fn the_population_graph_follows_each_folk_and_the_run_keeps_counts_by_year() {
        let mut w = watching();
        assert_eq!(w.counts.len(), 1, "year 0 is the first sample");
        let step = 1.01 / (YEARS_PER_SECOND * SPEEDS[w.speed] as f32);
        for _ in 0..30 {
            w.advance(step);
        }
        assert_eq!(w.counts.len(), w.year() as usize + 1);
        assert_eq!(
            w.counts.last().copied(),
            Some(w.atlas().people.living_by_folk())
        );
        let pixel = |g: &[u8], x: usize, y: usize| {
            let i = (y * GRAPH_W as usize + x) * 4;
            [g[i], g[i + 1], g[i + 2]]
        };
        let g = population_graph(&[[10, 0, 0, 0, 5, 2], [20, 0, 0, 0, 0, 1]]);
        assert_eq!(g.len(), (GRAPH_W * GRAPH_H * 4) as usize);
        let (right, top, floor) = (GRAPH_W as usize - 1, 0, GRAPH_H as usize - 1);
        assert_eq!(
            pixel(&g, right, top),
            FOLK_COLORS[0],
            "the tallest reaches the top"
        );
        assert_eq!(
            pixel(&g, 0, floor - floor / 2),
            FOLK_COLORS[0],
            "men start at half"
        );
        assert_eq!(pixel(&g, 0, floor - floor / 4), FOLK_COLORS[4]);
        assert_eq!(
            pixel(&g, right, floor),
            FOLK_COLORS[4],
            "goblins fall to the floor"
        );
        assert_eq!(
            pixel(&g, 0, floor - floor * 2 / 20),
            FOLK_COLORS[5],
            "half-elves have a line of their own"
        );
        assert_eq!(pixel(&g, 3, 3), [20, 20, 24], "empty ground is dark");
        assert_eq!(population_graph(&[]).len(), g.len());
        assert_eq!(
            folk_legend(Folk::Men, 12),
            format!("{} 12", Folk::Men.name())
        );
    }

    #[test]
    fn the_watched_map_tints_each_realms_land_and_its_border() {
        let mut w = watching();
        for _ in 0..20 {
            w.advance(10.0);
        }
        let atlas = w.atlas();
        let plain = crate::newworld::preview(atlas);
        let shown = preview_settled(atlas);
        let size = atlas.size;
        let (mut tinted, mut edges) = (0, 0);
        for y in 1..size - 1 {
            for x in 1..size - 1 {
                let i = ((y * size + x) * 4) as usize;
                let on_road = atlas.roads.iter().any(|r| r.cells.contains(&(x, y)));
                let town = atlas.settlements.iter().any(|s| (s.x, s.y) == (x, y));
                if on_road || town {
                    continue;
                }
                let owner = atlas.owner_at(x, y);
                let land = !atlas.get(x, y).biome.is_water();
                if owner.is_none() || !land {
                    assert_eq!(plain[i..i + 3], shown[i..i + 3], "unclaimed or sea is bare");
                    continue;
                }
                tinted += 1;
                assert_ne!(plain[i..i + 3], shown[i..i + 3]);
                if atlas.owner_at(x + 1, y) != owner {
                    edges += 1;
                    let f = crate::sitemap::faction_color(owner.unwrap());
                    let d = |a: u8, b: u8| a.abs_diff(b);
                    assert!(
                        (0..3).all(|c| d(shown[i + c], f[c]) <= d(plain[i + c], f[c])),
                        "a border sits nearer the realm colour"
                    );
                }
            }
        }
        assert!(tinted > 0 && edges > 0);
    }

    /// Steps of one watched history in which a road, a camp or nothing new
    /// came with the town count unchanged, checking each redraw.
    fn redraws_without_a_new_town(seed: u64) -> (usize, usize, usize) {
        let mut w = Watching::new(Atlas::generate_land(seed, 65), 9, 300);
        assert!(w.map_changed(), "the first look draws");
        assert!(!w.map_changed(), "nothing changed since");
        let count = |w: &Watching, kind| {
            w.atlas()
                .settlements
                .iter()
                .filter(|s| s.kind == kind)
                .count()
        };
        let step = 1.01 / (YEARS_PER_SECOND * SPEEDS[w.speed] as f32);
        let (mut by_road, mut by_camp, mut quiet) = (0, 0, 0);
        while !w.done() {
            let towns = count(&w, sim::SettlementKind::Town);
            let (camps, roads) = (count(&w, sim::SettlementKind::Camp), w.atlas().roads.len());
            let stamp = w.atlas().map_stamp();
            w.advance(step);
            let changed = w.map_changed();
            assert_eq!(changed, w.atlas().map_stamp() != stamp);
            if count(&w, sim::SettlementKind::Town) == towns {
                if w.atlas().roads.len() != roads {
                    assert!(changed);
                    by_road += 1;
                }
                if count(&w, sim::SettlementKind::Camp) != camps {
                    assert!(changed);
                    by_camp += 1;
                }
            }
            quiet += usize::from(!changed);
        }
        (by_road, by_camp, quiet)
    }

    #[test]
    fn the_map_redraws_when_a_road_or_camp_appears_though_the_town_count_stays() {
        let (mut by_road, mut by_camp, mut quiet) = (0, 0, 0);
        for seed in 1..=12 {
            let (r, c, q) = redraws_without_a_new_town(seed);
            (by_road, by_camp, quiet) = (by_road + r, by_camp + c, quiet + q);
            if by_road > 0 && by_camp > 0 && quiet > 0 {
                break;
            }
        }
        assert!(by_road > 0, "a road came with no new town");
        assert!(by_camp > 0, "a camp came with no new town");
        assert!(quiet > 0, "years with nothing new leave the picture alone");
    }

    #[test]
    fn the_watched_picture_shows_roads_bridges_and_camps() {
        let mut w = Watching::new(Atlas::generate_land(3, 65), 9, 300);
        while !w.done() {
            w.advance(10.0);
        }
        let atlas = w.atlas();
        let pixels = preview_settled(atlas);
        let at = |x: u32, y: u32| {
            let i = ((y * atlas.size + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let road = atlas.roads.iter().find(|r| r.cells.len() > 3).unwrap();
        let mid = road.cells[road.cells.len() / 2];
        let bridge = road.bridges(atlas).contains(&mid);
        let want = if bridge {
            crate::sitemap::BRIDGE
        } else {
            crate::sitemap::ROAD
        };
        assert_eq!(at(mid.0, mid.1), want);
        if let Some(c) = atlas.settlements.iter().enumerate().find_map(|(i, s)| {
            let standing = !atlas.people.lore.is_ruin(i as sim::SettlementId);
            (s.kind == sim::SettlementKind::Camp && standing).then_some(s)
        }) {
            assert_eq!(at(c.x, c.y), [225, 120, 90]);
        }
    }

    #[test]
    fn ten_minutes_run_250_years_at_the_slowest_speed() {
        let mut w = Watching::new(Atlas::generate_land(3, 65), 9, 500);
        for _ in 0..6000 {
            w.advance(0.1);
        }
        assert!((249..=250).contains(&w.year()), "year {}", w.year());
    }

    #[test]
    fn faster_runs_more_years_and_pause_runs_none() {
        let (mut slow, mut quick, mut still) = (watching(), watching(), watching());
        quick.faster();
        still.paused = true;
        for _ in 0..600 {
            for w in [&mut slow, &mut quick, &mut still] {
                w.advance(0.1);
            }
        }
        assert_eq!(still.year(), 0);
        assert!(quick.year() > slow.year() + slow.year() / 2);
    }

    #[test]
    fn stopping_now_gives_the_world_of_that_length() {
        let mut w = watching();
        while w.year() < 60 {
            w.advance(1.0);
        }
        let year = w.year();
        let stopped = w.settled();
        assert_eq!(
            stopped,
            Atlas::generate_with(3, 9, 65, year),
            "stopped at {year}"
        );
    }

    #[test]
    fn the_lines_keep_the_latest_events_and_the_run_ends_at_its_length() {
        let mut w = watching();
        for _ in 0..4000 {
            w.advance(1.0);
        }
        assert!(w.done());
        assert_eq!(w.year(), 125);
        assert_eq!(w.lines.len(), LINES);
        assert!(w.lines.iter().all(|l| l.is_ascii()), "font is ASCII only");
    }

    #[test]
    fn every_action_of_the_screen_has_a_button_to_click() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>();
        app.insert_resource(watching());
        app.add_systems(Startup, open);
        app.update();
        let picks: Vec<Pick> = app
            .world_mut()
            .query::<&PickButton>()
            .iter(app.world())
            .map(|b| b.0)
            .collect();
        for pick in [
            Pick::UseNow,
            Pick::Pause,
            Pick::Slower,
            Pick::Faster,
            Pick::Back,
        ] {
            assert!(picks.contains(&pick), "{pick:?} has no button");
        }
        assert_eq!(picks.len(), 5);
    }
}
