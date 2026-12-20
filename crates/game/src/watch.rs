//! Watching a world's history run: the year, the map as towns rise and the
//! latest events, with a way to stop at the current year and go on to pick
//! a site. The history is the same one an instant world gets (see 14).

use crate::legends::names_of_atlas;
use crate::newworld::{MAP_PX, button, preview_settled, text};
use crate::site::Chosen;
use crate::{Screen, button_color, worlds};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use sim::{Atlas, Worldgen, plain};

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
}

impl Watching {
    pub fn new(land: Atlas, history_seed: u64, length: i32) -> Watching {
        Watching {
            run: Worldgen::start(land, history_seed),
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
    Pause,
    Speed,
}

#[derive(Component)]
struct Status;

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
    commands.spawn((Camera2d, DespawnOnExit(Screen::Watch)));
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
    let left = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            ..default()
        })
        .add_children(&[map, bar])
        .id();
    let use_now = button(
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
        .with_child((text("Pause", 16.0), Label::Pause));
    let buttons = commands
        .spawn(Node {
            column_gap: Val::Px(8.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(8.0),
            ..default()
        })
        .add_children(&[use_now, pause, slower, faster, back])
        .id();
    let right = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(14.0),
            width: Val::Px(640.0),
            ..default()
        })
        .with_child(text("Making the history", 32.0))
        .with_child((text("", 20.0), Label::Year))
        .with_child((text("", 15.0), Label::Speed))
        .add_child(buttons)
        .with_child((text("", 15.0), Status))
        .with_child((text("", 15.0), Label::Events))
        .id();
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(32.0),
                ..default()
            },
            DespawnOnExit(Screen::Watch),
        ))
        .add_children(&[left, right]);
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
    fn the_map_redraws_when_a_road_or_camp_appears_though_the_town_count_stays() {
        let mut w = Watching::new(Atlas::generate_land(3, 65), 9, 300);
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
