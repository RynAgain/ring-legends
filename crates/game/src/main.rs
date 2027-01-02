mod action;
mod alerts;
mod anim;
mod app_icon;
mod arena;
mod beastlore;
mod binds;
mod feel;
mod fort;
mod founding;
mod fps;
mod homes;
mod hud;
mod iso_view;
mod keys;
mod land;
#[cfg(test)]
mod land_shots;
mod legends;
mod missions;
mod motion;
mod names;
mod newworld;
mod overlay;
mod pages;
mod panels;
mod people_art;
mod peoplelore;
mod perf;
mod planner;
mod rain;
mod render;
mod roles;
mod saves;
mod scroll;
mod shell_spawn;
mod site;
mod sitemap;
mod spells;
mod squads;
mod stamps;
mod suggest;
mod systems;
mod title;
mod tools;
mod ui;
mod undo;
mod units;
mod view;
mod watch;
// Nothing but its tests asks for a single tile yet.
#[allow(dead_code)]
mod water;
mod water_draw;
#[cfg(test)]
mod water_shots;
mod worlds;
mod year;

pub(crate) use action::*;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
pub(crate) use binds::*;
pub(crate) use iso_view::*;
use motion::{Crowd, Depth, Glide, Who};
pub(crate) use names::*;
pub(crate) use panels::*;
use render::{CitizenLook, Goods, ItemLook, Mark, Outfit, PlantLook, PlotLook, TILE, TreeLook};
pub(crate) use shell_spawn::*;
use sim::{
    AnimalId, AnimalOrder, Area, BUILD_TICKS, CHUNK, CitizenId, Command, CropKind, DigKind,
    DigOrder, Event, Furniture, Housing, HousingRule, ItemId, ItemKind, Labors, LifeStage, Link,
    MOVE_TICKS, Map, Mech, MechKind, Need, Piece, Pos, Post, Priority, Product, Quality, Recipe,
    Season, Select, Shape, Species, Stage, Stamp, TreatyKind, WorkshopKind, World, ZoneKind,
    material,
};
use std::collections::{BTreeMap, HashMap};
pub(crate) use systems::*;
pub(crate) use tools::*;
pub(crate) use ui::shell::{Hub, Layout};
pub(crate) use view::*;
use year::{Almanac, Year};

/// Levels of chunks under a new colony: 64 levels, room for the sky, the
/// hills, three cavern layers and the magma sea.
const DEPTH: i32 = 4;
/// Levels of chunks under the flat test map.
#[cfg(test)]
const FLAT_DEPTH: i32 = 2;
/// Play area chunks a side the tests build on.
#[cfg(test)]
const AREA: i32 = 4;
/// Ground level of the flat test map.
const SURFACE: i32 = 20;
/// Share of surface tiles that start with a grown tree on the test map.
#[cfg(test)]
const START_TREES: f32 = 0.05;
const START_CITIZENS: i32 = 7;
/// Wild animals roaming the test map on a 4 by 4 chunk play area;
/// larger areas get more in step.
#[cfg(test)]
const START_ANIMALS: usize = 12;
/// Food and drink brought along at embark, in units of one meal or drink.
const START_SUPPLIES: u16 = 150;
/// Seeds of each crop brought along at embark.
const START_SEEDS: u16 = 20;
/// Seeds of each extra crop (goldgrain, flax, hopvine, mirecap, palemalt,
/// silkcap):
/// enough to sow a few plots of each, so a plot set to one grows from day
/// one, while sunroot and dimcap stay the staples; more is bought at embark.
const START_TRIAL_SEEDS: u16 = 5;
/// Picks, and axes, brought along at embark: miners and woodcutters
/// work only with one in hand.
const START_TOOLS: u16 = 2;
/// Ticks per real second at each speed.
const SPEEDS: [f32; 3] = [10.0, 30.0, 90.0];
/// Ticks of play between autosaves. A save takes well under a
/// millisecond, so it runs between steps without a pause.
const AUTOSAVE_TICKS: u64 = 5_000;
/// Longest frame the simulation catches up on, so a stall does not turn
/// into a burst of fast-forwarded play.
const MAX_CATCH_UP: f32 = 0.1;
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 4.0;
/// Most notches one frame can zoom, so a flick cannot jump the whole range.
const MAX_NOTCHES_PER_FRAME: f32 = 3.0;
const PAN_SPEED: f32 = 700.0;
/// Most levels the stairwell tool reaches up or down from the dragged one.
const MAX_WELL: u8 = 9;

#[derive(Resource)]
struct Sim {
    world: World,
    paused: bool,
    speed: usize,
    accumulator: f32,
    deaths: u32,
    watch: alerts::Watch,
    /// Counts colonies loaded or started, so caches keyed by world
    /// versions are not fooled by another world with the same numbers.
    era: u64,
    /// The world folder the colony saves into.
    dir: Option<std::path::PathBuf>,
    /// Names this colony's saves, so colonies in one world keep apart.
    colony: String,
    /// The most common ground level, which the top line counts depth from.
    surface: i32,
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args
        .next()
        .is_some_and(|arg| arg == "--export-citizen-sprites")
    {
        let Some(path) = args.next() else {
            eprintln!("Usage: ring-legends --export-citizen-sprites <output.png>");
            std::process::exit(2);
        };
        if let Err(error) = export_citizen_sprites(std::path::Path::new(&path)) {
            eprintln!("Could not export citizen sprites: {error}");
            std::process::exit(1);
        }
        return;
    }
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Ring Legends".into(),
                resolution: (1600, 900).into(),
                resize_constraints: WindowResizeConstraints {
                    min_width: 1280.0,
                    min_height: 720.0,
                    ..default()
                },
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb_u8(10, 10, 14)))
        .add_plugins(game)
        .run();
}

/// Every screen's plugin and the play systems: all of the app but the
/// window and renderer that `DefaultPlugins` brings.
fn game(app: &mut App) {
    app.init_state::<Screen>()
        .add_plugins((
            app_icon::plugin,
            title::plugin,
            arena::plugin,
            newworld::plugin,
            watch::plugin,
            site::plugin,
            founding::plugin,
            legends::plugin,
            scroll::plugin,
            render::icons::plugin,
            perf::plugin,
            fps::plugin,
        ))
        .init_resource::<Layout>()
        .init_resource::<ui::float::FloatPos>()
        .add_systems(
            Update,
            (
                ui::float::drag
                    .after(scroll::ScrollSet)
                    .run_if(fps::in_fort),
                ui::float::block_map
                    .after(ui::float::drag)
                    .after(ui_buttons)
                    .before(camera_controls)
                    .before(pointer),
                ui::float::panel,
                suggest::stamp_menu
                    .run_if(fps::in_fort)
                    .after(ui_buttons)
                    .before(camera_controls)
                    .before(iso_camera)
                    .before(pointer),
            )
                .run_if(in_state(Screen::Playing)),
        )
        .init_resource::<ui::map::Ping>()
        .init_resource::<IsoArt>()
        .init_resource::<rain::Rain>()
        .init_resource::<water::Survey>()
        .add_plugins(water_draw::plugin)
        .init_resource::<Canopy>()
        .init_resource::<IsoBox>()
        .add_systems(Update, apply_ui_scale)
        .add_systems(OnEnter(Screen::Playing), setup)
        .add_systems(OnExit(Screen::Playing), (leave_play, rain::leave))
        .add_systems(
            Update,
            (
                ui_buttons.after(scroll::ScrollSet).run_if(fps::in_fort),
                text_entry.run_if(fps::in_fort),
                keyboard.run_if(fps::in_fort),
                (camera_controls, iso_camera).run_if(fps::in_fort),
                pointer.run_if(fps::in_fort),
                step_sim,
                (
                    rain::pass,
                    water::survey,
                    water_draw::resurvey,
                    draw_map,
                    draw_iso,
                    canopy,
                    rain::draw,
                )
                    .chain(),
                sync_citizens,
                sync_animals,
                (sync_raiders, sync_monsters, sync_bodies),
                (
                    markers,
                    iso_view::iso_quad,
                    iso_view::grow,
                    power_overlay,
                    draw_overlay,
                ),
                refresh_fill,
                stamp_ghosts,
                hud,
                toolbar,
                keep_burrow,
                open_trade,
                (history_scroll, refresh_needs),
                side_panel,
                (
                    (
                        ui::shell::update_layout,
                        ui::shell::place_regions,
                        ui::shell::place_combat_log,
                        ui::shell::fit_lists,
                        ui::shell::hub_title,
                    ),
                    help_panel,
                    loss_panel,
                    alert_list,
                    ui::next::next_thing,
                    ui::inspector::panel,
                    ui::links::draw,
                    (
                        ui::map::alert_ping,
                        ui::map::marks,
                        ui::map::name_tags,
                        ui::map::level_strip,
                        ui::map::legend,
                    )
                        .chain(),
                    hover_box,
                    menu_panel,
                ),
            )
                .chain()
                .run_if(in_state(Screen::Playing)),
        );
}

#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Screen {
    #[default]
    Title,
    NewWorld,
    /// The history of a new world running, watched.
    Watch,
    Site,
    Founding,
    Playing,
    /// A saved world's history, read from the title screen.
    Legends,
}

type Drawn = Or<(With<Sprite>, With<Node>, With<Camera>, With<Text2d>)>;

/// Clears everything play drew, including sprites and panels spawned
/// after setup, so the next colony starts from an empty scene.
fn leave_play(mut commands: Commands, drawn: Query<Entity, (Drawn, Without<ChildOf>)>) {
    for entity in &drawn {
        commands.entity(entity).despawn();
    }
}

/// A colony on the flat test map.
#[cfg(test)]
fn new_sim(seed: u64, chunks: i32) -> Sim {
    use sim::Rng;
    let mut rng = Rng::new(seed);
    let map = Map::layered(chunks, chunks, FLAT_DEPTH, SURFACE, &mut rng);
    let (sx, sy, _) = map.size();
    // Trees draw from their own stream, so the map stays the same.
    let mut trees = Rng::new(seed ^ 0x94d0_49bb_1331_11eb);
    let trees = (0..sy)
        .flat_map(|y| (0..sx).map(move |x| Pos::new(x, y, SURFACE)))
        .filter(|_| trees.chance(START_TREES))
        .collect();
    // Animals draw from their own stream too.
    let mut herd = Rng::new(seed ^ 0xd6e8_feb8_6659_fd93);
    let count = START_ANIMALS * (chunks * chunks) as usize / 16;
    let animals = Species::ALL
        .into_iter()
        .cycle()
        .take(count)
        .map(|species| {
            let at = Pos::new(herd.range_i32(0, sx), herd.range_i32(0, sy), SURFACE);
            (at, species)
        })
        .collect();
    let people = sim::Register::lineage(seed, 6);
    let plan = founding::Plan::standard(&people, seed);
    let ground = sim::Ground {
        map,
        start: Pos::new(sx / 2, sy / 2, SURFACE),
        trees,
        plants: Vec::new(),
        animals,
        magma: Vec::new(),
    };
    found(ground, people, &plan)
}

/// A colony on the ground of a world map site.
#[cfg(test)]
fn site_sim(atlas: &sim::Atlas, at: (u32, u32), chunks: i32, plan: &founding::Plan) -> Sim {
    let corner = sim::middle_corner(chunks);
    site_sim_at(atlas, at, corner, chunks, plan).expect("the middle of a land region")
}

/// The same on the square whose corner lies `corner` chunks from the
/// region's.
fn site_sim_at(
    atlas: &sim::Atlas,
    (x, y): (u32, u32),
    corner: (i32, i32),
    chunks: i32,
    plan: &founding::Plan,
) -> Result<Sim, &'static str> {
    let ground = atlas.ground_at(x, y, corner, chunks, DEPTH)?;
    let start = ground.start;
    let mut sim = found(ground, atlas.people.clone(), plan);
    let mut map = sim::WorldMap::new(atlas, (x, y));
    map.welcome(plan.founders.iter().map(|&p| atlas.people.get(p).home));
    sim.world.set_world_map(map);
    sim.world.lay_ruined_library(start);
    Ok(sim)
}

/// The embark: the founders in a row at the start, supplies below them,
/// tame animals above.
fn found(ground: sim::Ground, people: sim::Register, plan: &founding::Plan) -> Sim {
    use founding::Supply;
    let sim::Ground {
        map,
        start,
        trees,
        plants,
        animals,
        magma,
    } = ground;
    let spot = |x: i32, y: i32| map.top(x, y).unwrap_or(Pos::new(x, y, start.z));
    let row = |n: usize, i: usize, dy: i32| spot(start.x - n as i32 / 2 + i as i32, start.y + dy);
    let n = plan.founders.len();
    let mut goods = Vec::new();
    let mut items = Vec::new();
    let mut tame = Vec::new();
    for (supply, amount) in plan.supplies().filter(|&(_, n)| n > 0) {
        match supply {
            Supply::Goods(m) => goods.push((m, amount)),
            Supply::Item(kind) => items.extend((0..amount).map(|_| kind)),
            Supply::Tame(species) => tame.extend((0..amount).map(|_| species)),
        }
    }
    // Two piles a row, as the embark always laid food and drink, then seed.
    let goods: Vec<(Pos, sim::MaterialId, u16)> = goods
        .into_iter()
        .enumerate()
        .map(|(i, (m, amount))| {
            let dx = if i % 2 == 0 { -1 } else { 1 };
            (spot(start.x + dx, start.y + 2 + i as i32 / 2), m, amount)
        })
        .collect();
    let item_row = 2 + goods.len().div_ceil(2) as i32;
    let founders: Vec<Pos> = (0..n).map(|i| row(n, i, 0)).collect();
    let tame: Vec<(Pos, Species)> = (tame.iter().enumerate())
        .map(|(i, &species)| (row(tame.len(), i, -2), species))
        .collect();
    let items: Vec<(Pos, sim::ItemKind)> = (items.iter().enumerate())
        .map(|(i, &kind)| (row(items.len(), i, item_row), kind))
        .collect();
    let mut world = World::new(map);
    world.set_people(people);
    world.set_difficulty(plan.difficulty);
    world.set_siege_dig(plan.siege_dig);
    world.fill_magma(&magma);
    for at in trees {
        world.submit(Command::PlantTree { at, grown: true });
    }
    for (at, kind) in plants {
        world.submit(Command::PlantWild {
            at,
            kind,
            grown: true,
        });
    }
    for (at, species) in animals {
        world.submit(Command::SpawnAnimal { at, species });
    }
    for (at, &person) in founders.into_iter().zip(&plan.founders) {
        world.submit(Command::SpawnPerson { at, person });
    }
    for (at, species) in tame {
        world.submit(Command::SpawnTame { at, species });
    }
    for (at, kind) in items {
        world.submit(Command::AddItem {
            at,
            kind,
            material: material::IRON_BAR,
        });
    }
    for (at, material, amount) in goods {
        world.submit(Command::AddGoods {
            at,
            material,
            amount,
        });
    }
    world.apply_pending();
    Sim::running(world)
}

/// The ground level most columns have.
fn surface(map: &Map) -> i32 {
    let (sx, sy, sz) = map.size();
    let mut count = vec![0; sz as usize];
    for y in 0..sy {
        for x in 0..sx {
            if let Some(p) = map.top(x, y) {
                count[p.z as usize] += 1;
            }
        }
    }
    (0..sz)
        .max_by_key(|&z| (count[z as usize], -z))
        .unwrap_or(SURFACE)
}

impl Sim {
    fn running(world: World) -> Sim {
        Sim {
            surface: surface(world.map()),
            world,
            paused: false,
            speed: 0,
            accumulator: 0.0,
            deaths: 0,
            watch: alerts::Watch::default(),
            era: 0,
            dir: None,
            colony: String::new(),
        }
    }

    /// Changes the alert settings and keeps them in the world's folder.
    fn change_alert_settings(&mut self, change: impl FnOnce(&mut alerts::Settings)) {
        change(self.watch.settings_mut());
        if let Some(dir) = &self.dir {
            // A failed write only loses the choice on the next start.
            let _ = self.watch.settings().save(dir);
        }
    }

    fn in_dir(mut self, dir: std::path::PathBuf, colony: &str) -> Sim {
        self.watch = alerts::Watch::with_settings(alerts::Settings::load(&dir));
        name_fort(&mut self.world, colony);
        Sim {
            dir: Some(dir),
            colony: colony.to_owned(),
            ..self
        }
    }

    fn autosave(&self) -> Result<(), String> {
        let dir = self.dir.as_ref().ok_or("no folder to save into")?;
        saves::write(dir, &saves::named(&self.colony, saves::AUTO), &self.world)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn save(&self, dir: &std::path::Path, name: &str) -> String {
        match saves::write(dir, name, &self.world) {
            Ok(_) => format!("Saved: {name}"),
            Err(e) => format!("Could not save: {e}"),
        }
    }

    /// Replaces the running colony with a saved one. On failure the
    /// running colony carries on untouched.
    fn load(&mut self, dir: &std::path::Path, name: &str, view: &mut View) -> String {
        match saves::read(dir, name) {
            Ok(mut world) => {
                name_fort(&mut world, saves::split(name).0);
                self.surface = surface(world.map());
                self.world = world;
                self.accumulator = 0.0;
                self.deaths = 0;
                self.watch = alerts::Watch::with_settings(self.watch.settings().clone());
                self.era += 1;
                view.selected = None;
                view.drag_start = None;
                view.site_page = None;
                view.linking = None;
                view.lever_link = false;
                view.z = view.z.clamp(0, self.world.map().size().2 - 1);
                format!("Loaded the {name} save at tick {}", self.world.tick())
            }
            Err(e) => format!("Could not load: {e}"),
        }
    }
}

/// Saves from before coins do not hold the fort's name; its save does.
fn name_fort(world: &mut World, colony: &str) {
    if world.fort_name().is_empty() {
        world.name_fort(colony);
    }
}

/// A group the size of the embark, carrying the embark's supplies.
fn reclaim() -> Command {
    let mut provisions = vec![
        (material::FOOD, START_SUPPLIES),
        (material::DRINK, START_SUPPLIES),
        (material::SUNROOT_SEED, START_SEEDS),
        (material::DIMCAP_SEED, START_SEEDS),
    ];
    provisions.extend(
        CropKind::ALL
            .into_iter()
            .map(|k| k.seed())
            .filter(|&m| m != material::SUNROOT_SEED && m != material::DIMCAP_SEED)
            .map(|m| (m, START_TRIAL_SEEDS)),
    );
    Command::SendSettlers {
        count: START_CITIZENS as u16,
        provisions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Rng;

    /// Bevy checks that a system's queries cannot alias only when the
    /// schedule is built, which the window does at start; a clash there
    /// stops the game before its first frame.
    #[test]
    fn every_schedule_builds_without_clashing_queries() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ))
        .add_plugins(game);
        let world = app.world_mut();
        let labels: Vec<_> = world
            .resource::<Schedules>()
            .iter()
            .map(|(_, s)| s.label())
            .collect();
        for label in labels {
            world.schedule_scope(label, |world, schedule| {
                schedule
                    .initialize(world)
                    .unwrap_or_else(|e| panic!("{label:?} does not build: {e}"));
            });
        }
    }

    #[test]
    fn every_buildable_piece_costs_only_build_materials() {
        for piece in PIECES {
            for part in piece.cost() {
                for m in part.materials {
                    assert!(
                        sim::BUILD_MATERIALS.contains(m),
                        "{piece:?} costs material {m:?}, which sites cannot hold"
                    );
                }
            }
        }
    }
    #[test]
    fn a_site_colony_camps_on_its_own_ground() {
        let atlas = sim::Atlas::generate(5, 65);
        let hills = (0..65)
            .flat_map(|y| (0..65).map(move |x| (x, y)))
            .find(|&(x, y)| atlas.get(x, y).biome == sim::Biome::Hills)
            .expect("hills in world 5");
        let ground = atlas.ground(hills.0, hills.1, AREA, DEPTH);
        let plan = founding::Plan::standard(&atlas.people, atlas.site_seed(hills.0, hills.1));
        let sim = site_sim(&atlas, hills, AREA, &plan);
        let start = ground.start;
        let at: Vec<Pos> = sim.world.citizens().iter().map(|(_, c)| c.pos).collect();
        assert_eq!(at.len(), START_CITIZENS as usize);
        assert!(
            at.iter().all(|p| p.y == start.y && p.z == start.z),
            "{at:?}"
        );
        assert_eq!(sim.world.stock(material::FOOD), u32::from(START_SUPPLIES));
        assert_eq!(sim.world.trees().len(), ground.trees.len());
        assert_eq!(sim.world.animals().len(), ground.animals.len());
        assert_eq!(sim.surface, surface(&ground.map));
        assert_ne!(
            sim.surface, SURFACE,
            "hills ground is not the flat test map"
        );
    }

    #[test]
    fn the_world_panel_lists_factions_by_their_nearest_town() {
        let atlas = sim::Atlas::generate(5, 65);
        let plan = founding::Plan::standard(&atlas.people, 3);
        let nearest = |map: &sim::WorldMap, f: &sim::Faction| {
            f.towns
                .iter()
                .filter_map(|&t| map.days_away[usize::from(t)])
                .min()
                .unwrap_or(u32::MAX)
        };
        let site = (0..atlas.size * atlas.size)
            .map(|i| (i % atlas.size, i / atlas.size))
            .filter(|&(x, y)| atlas.can_settle(x, y))
            .find(|&s| {
                let map = sim::WorldMap::new(&atlas, s);
                let d: Vec<u32> = map.factions.iter().map(|f| nearest(&map, f)).collect();
                d.windows(2).any(|w| w[0] > w[1])
            })
            .expect("a site nearer a later faction");
        let sim = site_sim(&atlas, site, AREA, &plan);
        let map = sim.world.world_map();
        let known = sim::Known::of(&legends::names_of_world(&sim.world), true);
        let near = |f: &sim::Faction| {
            f.towns
                .iter()
                .filter(|&&t| known.place(t))
                .filter_map(|&t| map.days_away[usize::from(t)])
                .min()
                .unwrap_or(u32::MAX)
        };
        let mut want: Vec<(usize, &sim::Faction)> = map
            .factions
            .iter()
            .enumerate()
            .filter(|&(f, _)| known.realm(f as sim::FactionId))
            .collect();
        want.sort_by_key(|&(_, f)| near(f));
        let heads: Vec<String> = panel_lines(&sim, Panel::World)
            .into_iter()
            .filter(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_)))))
            .map(|(_, l)| l)
            .collect();
        assert!(!heads.is_empty());
        assert_eq!(heads.len(), want.len());
        for (head, (_, f)) in heads.iter().zip(want) {
            assert!(head.starts_with(&format!("{}:", f.name)), "{head}");
        }
    }

    #[test]
    fn the_world_panel_shows_each_ruler_and_lists_warrens_under_goblin_factions() {
        let atlas = sim::Atlas::generate(5, 65);
        let site = site::start(&atlas);
        let plan = founding::Plan::standard(&atlas.people, 3);
        let sim = site_sim(&atlas, site, AREA, &plan);
        let lines: Vec<String> = panel_lines(&sim, Panel::World)
            .into_iter()
            .map(|(_, l)| l)
            .collect();
        let known = sim::Known::of(&legends::names_of_world(&sim.world), true);
        let mut shown = 0;
        for (f, faction) in atlas.factions.iter().enumerate() {
            let ruler = atlas.people.get(faction.ruler.unwrap());
            let head = lines
                .iter()
                .find(|l| l.starts_with(&format!("{}:", faction.name)));
            if !known.realm(f as sim::FactionId) {
                assert!(head.is_none(), "an unheard realm is not listed");
                continue;
            }
            shown += 1;
            let head = head.unwrap();
            assert!(
                head.contains(&format!(", ruled by {}", ruler.name())),
                "{head}"
            );
            assert_eq!(head.ends_with(", a demon"), ruler.demon, "{head}");
            let noun = if faction.is_warren() {
                "warren"
            } else {
                "town"
            };
            assert!(head.contains(&format!(" {noun}")), "{head}");
        }
        assert!(shown > 0);
        for (i, warren) in atlas.settlements.iter().enumerate() {
            if warren.kind != sim::SettlementKind::Warren {
                continue;
            }
            let listed = lines
                .iter()
                .any(|l| l.starts_with(&format!("  Warren of {}:", warren.name)));
            let in_a_realm = atlas.factions[usize::from(warren.faction)]
                .towns
                .contains(&(i as sim::SettlementId));
            let heard =
                known.place(i as sim::SettlementId) && known.realm(warren.faction) && in_a_realm;
            assert_eq!(listed, heard, "{}", warren.name);
        }
    }

    #[test]
    fn the_world_panel_lists_towns_nearest_first() {
        let atlas = sim::Atlas::generate(5, 65);
        let site = site::start(&atlas);
        let plan = founding::Plan::standard(&atlas.people, 3);
        let sim = site_sim(&atlas, site, AREA, &plan);
        let lines = panel_lines(&sim, Panel::World);
        assert_eq!(lines[0].1, "World (F4)");
        let map = sim.world.world_map();
        // Only the realms and towns the colony has heard of are listed, and
        // a town the history ruined belongs to no realm.
        let known = sim::Known::of(&legends::names_of_world(&sim.world), true);
        let heard = |f: usize| known.realm(f as sim::FactionId);
        let shown = |f: usize| -> Vec<sim::SettlementId> {
            map.factions[f]
                .towns
                .iter()
                .copied()
                .filter(|&t| known.place(t))
                .collect()
        };
        let realms = (0..map.factions.len()).filter(|&f| heard(f)).count();
        let held: usize = (0..map.factions.len())
            .filter(|&f| heard(f))
            .map(|f| shown(f).len())
            .sum();
        assert!(realms > 0 && held > 0);
        assert!(held < atlas.settlements.len());
        let listed = lines
            .iter()
            .filter(|(a, _)| {
                matches!(
                    a,
                    Some(Action::Page(
                        hud::WorldPage::Faction(_) | hud::WorldPage::Town(_)
                    ))
                )
            })
            .count();
        assert_eq!(listed, held + realms);
        let first = lines
            .iter()
            .position(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_)))))
            .unwrap();
        let (i, town) = (0..atlas.settlements.len())
            .filter(|&i| heard(usize::from(atlas.settlements[i].faction)))
            .filter(|&i| known.place(i as sim::SettlementId))
            .filter_map(|i| map.days_away[i].map(|d| (d, i)))
            .min()
            .map(|(_, i)| (i, &atlas.settlements[i]))
            .unwrap();
        let days = map.days_away[i].unwrap();
        let living = sim
            .world
            .people()
            .living_at(sim::Home::Town(i as sim::SettlementId));
        assert!(living > 0);
        let f = usize::from(town.faction);
        let faction = &atlas.factions[f];
        let from_there = plan
            .founders
            .iter()
            .filter(|&&p| {
                matches!(atlas.people.get(p).home,
                    sim::Home::Town(t) if atlas.settlements[usize::from(t)].faction == town.faction)
            })
            .count() as i8;
        let standing = (from_there * sim::FOUNDER_GOODWILL).min(sim::MOST_GOODWILL);
        assert_eq!(sim.world.world_map().standing[f], standing);
        let n = shown(f).len();
        assert_eq!(
            lines[first].1,
            format!(
                "{}: {}, {n} town{}, ruled by {}",
                faction.name,
                sim::standing(standing),
                if n == 1 { "" } else { "s" },
                atlas.people.get(faction.ruler.unwrap()).name()
            )
        );
        assert_eq!(
            lines[first + 1].1,
            format!(
                "  Town of {}: {} day{} {}, {living} living",
                town.name,
                days,
                if days == 1 { "" } else { "s" },
                sim::direction(site, (town.x, town.y))
            )
        );
        let bare = new_sim(1, AREA);
        assert_eq!(
            panel_lines(&bare, Panel::World)[1].1,
            "This colony has no map of the world"
        );
        assert!(hud::date_label(&bare.world).starts_with("Spring 1, Year "));
    }

    pub(crate) fn world_sim() -> Sim {
        world_sim_seeded(5)
    }

    pub(crate) fn world_sim_seeded(seed: u64) -> Sim {
        let atlas = sim::Atlas::generate(seed, 65);
        let site = site::start(&atlas);
        let plan = founding::Plan::standard(&atlas.people, 3);
        site_sim(&atlas, site, AREA, &plan)
    }

    /// The first town the colony can walk to.
    fn near_town(sim: &Sim) -> sim::SettlementId {
        let map = sim.world.world_map();
        (0..map.settlements.len() as sim::SettlementId)
            .find(|&t| map.days_away[usize::from(t)].is_some())
            .unwrap()
    }

    #[test]
    fn faction_and_town_rows_open_pages_and_esc_goes_back_to_the_list() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let lines = shown_lines(&sim, &view, Panel::World);
        let faction_row = lines
            .iter()
            .find(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_)))))
            .unwrap();
        let town_row = lines
            .iter()
            .find(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Town(_)))))
            .unwrap();
        let Some(Action::Page(hud::WorldPage::Town(t))) = town_row.0 else {
            unreachable!()
        };
        dispatch(&mut view, &mut sim, town_row.0.unwrap());
        let page = shown_lines(&sim, &view, Panel::World);
        let town = &sim.world.world_map().settlements[usize::from(t)];
        assert_eq!(page[0].1, format!("Town of {}", town.name));
        assert!(page.iter().any(|(_, l)| l.ends_with(" living")));
        assert_eq!(
            page.last().unwrap(),
            &(Some(Action::Back), "Back".to_string())
        );
        assert!(page.iter().any(|(a, _)| *a == Some(Action::SendEnvoy)));
        let sideways = page
            .iter()
            .find_map(|(a, _)| match a {
                Some(Action::Page(hud::WorldPage::Faction(f))) => Some(*f),
                _ => None,
            })
            .expect("a link to the faction");
        dispatch(
            &mut view,
            &mut sim,
            Action::Page(hud::WorldPage::Faction(sideways)),
        );
        let page = shown_lines(&sim, &view, Panel::World);
        assert_eq!(
            page[0].1,
            sim.world.world_map().factions[usize::from(sideways)].name
        );
        assert!(page.iter().any(|(_, l)| l == "No treaties"));
        assert!(page.iter().any(|(_, l)| l.starts_with("  Town of ")));
        assert!(faction_row.1.contains(&page[0].1));
        view.act(Action::Back);
        assert_eq!(view.world_page, None);
        assert_eq!(view.panel, Some(Panel::World));
        assert_eq!(shown_lines(&sim, &view, Panel::World)[0].1, "World (F4)");
        view.act(Action::Back);
        assert_eq!(view.panel, None);
    }

    #[test]
    fn a_faction_page_reached_by_clicking_shows_how_many_traps_it_knows() {
        let mut sim = world_sim();
        let at = |x| sim::Pos::new(x, 5, 5);
        sim.world.teach_trap_for_tests(0, at(1));
        sim.world.teach_trap_for_tests(0, at(2));
        sim.world.teach_trap_for_tests(1, at(3));
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let row = shown_lines(&sim, &view, Panel::World)
            .into_iter()
            .find_map(|(a, _)| match a {
                Some(Action::Page(hud::WorldPage::Faction(0))) => a,
                _ => None,
            })
            .expect("a clickable row for the first faction");
        dispatch(&mut view, &mut sim, row);
        let page = shown_lines(&sim, &view, Panel::World);
        assert!(page.iter().any(|(_, l)| l == "Traps known: 2"), "{page:?}");
        assert!(page.iter().all(|(_, l)| !l.contains("5, 5")), "no tiles");
    }

    #[test]
    fn a_faction_page_shows_its_treaties_with_the_time_left() {
        let mut sim = world_sim();
        let mut map = sim.world.world_map().clone();
        map.sign(0, TreatyKind::Trade, 7 * sim::DAY_TICKS + sim.world.tick());
        sim.world.set_world_map(map);
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        view.act(Action::Page(hud::WorldPage::Faction(0)));
        let page = shown_lines(&sim, &view, Panel::World);
        assert!(
            page.iter().any(|(_, l)| l == "Trade: 7 days left"),
            "{page:?}"
        );
    }

    #[test]
    fn send_envoy_says_why_it_cannot_and_sends_when_it_can() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let t = near_town(&sim);
        view.act(Action::Page(hud::WorldPage::Town(t)));
        let send = |sim: &Sim, view: &View| {
            shown_lines(sim, view, Panel::World)
                .into_iter()
                .find(|(_, l)| l.starts_with("Send envoy"))
                .unwrap()
        };
        assert_eq!(
            send(&sim, &view),
            (Some(Action::SendEnvoy), "Send envoy".into())
        );
        view.act(Action::CycleOffer);
        assert_eq!(view.offer, TreatyKind::Migration);
        let before = sim.world.citizens().len();
        dispatch(&mut view, &mut sim, Action::SendEnvoy);
        sim.world.apply_pending();
        sim.world.step();
        assert_eq!(sim.world.citizens().len(), before);
        assert!(sim.world.parties().is_empty());
        for _ in 0..20_000 {
            if !sim.world.parties().is_empty() {
                break;
            }
            sim.world.step();
        }
        assert_eq!(sim.world.citizens().len(), before - 1);
        let party = &sim.world.parties()[0];
        assert_eq!(party.purpose, sim::Purpose::Envoy);
        assert_eq!(party.treaty, Some(TreatyKind::Migration));
        let mut map = sim.world.world_map().clone();
        map.days_away[usize::from(t)] = None;
        sim.world.set_world_map(map);
        assert_eq!(send(&sim, &view), (None, "Send envoy: Across water".into()));
    }

    #[test]
    fn every_envoy_action_is_a_clickable_line() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        let list = shown_lines(&sim, &view, Panel::World);
        assert!(
            list.iter()
                .any(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_))))),
            "a faction row opens its page"
        );
        let t = near_town(&sim);
        assert!(
            list.iter()
                .any(|(a, _)| *a == Some(Action::Page(hud::WorldPage::Town(t)))),
            "a town row opens its page"
        );
        view.act(Action::Page(hud::WorldPage::Town(t)));
        let page = shown_lines(&sim, &view, Panel::World);
        for (label, action) in [
            ("Offer", Action::CycleOffer),
            ("Envoy", Action::CycleEnvoy),
            ("Send envoy", Action::SendEnvoy),
            ("Back", Action::Back),
        ] {
            assert!(
                page.iter()
                    .any(|(a, l)| *a == Some(action) && l.starts_with(label)),
                "{label} is a button: {page:?}"
            );
        }
        assert!(
            page.iter()
                .any(|(a, _)| matches!(a, Some(Action::Page(hud::WorldPage::Faction(_))))),
            "the faction row opens its page"
        );
        dispatch(&mut view, &mut sim, Action::Back);
        assert!(view.world_page.is_none());
    }

    #[test]
    fn the_envoy_button_cycles_through_adults() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::Panel(Panel::World));
        view.act(Action::Page(hud::WorldPage::Town(near_town(&sim))));
        let adults = View::adults(&sim.world);
        assert!(adults.len() >= 2);
        let first = view.picked_envoy(&sim.world).unwrap();
        dispatch(&mut view, &mut sim, Action::CycleEnvoy);
        assert_ne!(view.envoy, Some(first));
        assert!(adults.contains(&view.envoy.unwrap()));
    }

    #[test]
    fn a_colony_is_founded_with_the_plan_and_the_world_register() {
        use founding::Supply;
        let atlas = sim::Atlas::generate(5, 65);
        let site = site::start(&atlas);
        let mut plan = founding::Plan::standard(&atlas.people, 3);
        plan.founders.truncate(4);
        for (i, supply) in Supply::ALL.into_iter().enumerate() {
            plan.amounts[i] = match supply {
                Supply::Goods(_) => 30,
                Supply::Item(_) => 2,
                Supply::Tame(_) => 1,
            };
        }
        let sim = site_sim(&atlas, site, AREA, &plan);
        let world = &sim.world;
        assert_eq!(world.people().len(), atlas.people.len());
        assert_eq!(world.year(), atlas.people.year);
        for id in 0..atlas.people.len() as sim::PersonId {
            let mut expected = atlas.people.get(id).clone();
            if plan.founders.contains(&id) {
                expected.home = sim::Home::Colony;
                expected.allegiance = sim::Allegiance::Colony;
            }
            assert_eq!(world.people().get(id), &expected);
        }
        let mut map = sim::WorldMap::new(&atlas, site);
        map.welcome(plan.founders.iter().map(|&p| atlas.people.get(p).home));
        assert_eq!(world.world_map(), &map);
        assert_ne!(map.standing, vec![0; map.factions.len()]);
        let mut people: Vec<_> = world.citizens().iter().map(|(_, c)| c.person).collect();
        people.sort();
        let mut want: Vec<_> = plan.founders.iter().copied().map(Some).collect();
        want.sort();
        assert_eq!(people, want);
        for m in [
            material::WOOD,
            material::STONE,
            material::COPPER_BAR,
            material::IRON_BAR,
            material::DIMCAP_SEED,
        ] {
            assert_eq!(world.stock(m), 30, "{}", render::material_name(m));
        }
        assert!(
            world
                .piles()
                .values()
                .all(|p| p.material != material::METAL)
        );
        assert!(
            world
                .items()
                .iter()
                .all(|(_, i)| i.material != material::METAL)
        );
        let picks = world
            .items()
            .iter()
            .filter(|(_, i)| i.kind == sim::ItemKind::Pick);
        assert_eq!(picks.count(), 2);
        assert_eq!(world.items().len(), 4);
        let tame: Vec<_> = world.animals().iter().filter(|(_, a)| a.tame()).collect();
        assert_eq!(tame.len(), 3);
    }

    #[test]
    fn a_click_picks_the_nearest_creature_within_reach() {
        let drawn = [(1, Vec2::new(0.0, 0.0)), (2, Vec2::new(10.0, 0.0))];
        assert_eq!(nearest(Vec2::new(6.0, 0.0), drawn.into_iter()), Some(2));
        assert_eq!(nearest(Vec2::new(4.0, 1.0), drawn.into_iter()), Some(1));
        assert_eq!(nearest(Vec2::new(40.0, 0.0), drawn.into_iter()), None);
    }

    #[test]
    fn brush_line_has_no_gaps() {
        let stroke = line(Pos::new(0, 0, 3), Pos::new(5, 2, 3));
        assert_eq!(stroke.len(), 6);
        assert_eq!(stroke.first(), Some(&Pos::new(0, 0, 3)));
        assert_eq!(stroke.last(), Some(&Pos::new(5, 2, 3)));
        assert!(stroke.windows(2).all(|w| w[0].touches_horizontally(w[1])));
        assert_eq!(
            line(Pos::new(2, 2, 0), Pos::new(2, 2, 4)),
            vec![Pos::new(2, 2, 4)]
        );
    }

    #[test]
    fn typed_levels_clamp_onto_the_map() {
        assert_eq!(parse_level(" 12 ", 32), Some(12));
        assert_eq!(parse_level("-4", 32), Some(0));
        assert_eq!(parse_level("99", 32), Some(31));
        assert_eq!(parse_level("", 32), None);
    }

    #[test]
    fn typed_zoom_is_a_percent() {
        assert_eq!(parse_zoom("200"), Some(0.5));
        assert_eq!(parse_zoom("50%"), Some(2.0));
        assert_eq!(parse_zoom("1"), Some(MAX_ZOOM));
        assert_eq!(parse_zoom("0"), None);
        assert_eq!(parse_zoom("abc"), None);
        assert_eq!(zoom_percent(0.5), 200.0);
    }

    #[test]
    fn a_work_cell_cycles_off_then_one_to_seven_then_off() {
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        w.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        w.apply_pending();
        let id = w.citizens().iter().next().unwrap().0;
        let step = |w: &mut World| {
            let c = work_cell_command(w, id, Labors::MINING).unwrap();
            w.submit(c);
            w.apply_pending();
            let c = w.citizens().get(id).unwrap();
            (
                c.labors.contains(Labors::MINING),
                c.priority(Labors::MINING).level(),
            )
        };
        assert_eq!(step(&mut w), (true, 5));
        for level in 6..=7 {
            assert_eq!(step(&mut w), (true, level));
        }
        assert!(!step(&mut w).0);
        assert_eq!(step(&mut w), (true, 1));
        let rows = work_rows(&w, false);
        assert_eq!(rows.len(), 3, "heads, the sort row, then one citizen");
        assert_eq!(rows[2].len(), 1 + LABORS.len());
    }

    #[test]
    fn the_work_grid_is_reachable_by_clicking() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Work))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        sim.world.apply_pending();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Work));
        assert_eq!(view.panel, Some(Panel::Work));
        let rows = side_rows(&sim, &view);
        assert!(rows[1][0].0.is_some(), "the sort row is a button");
        let cell = rows[2][1].0.expect("an adult's labor cell is a button");
        dispatch(&mut view, &mut sim, cell);
        sim.world.apply_pending();
        let id = sim.world.citizens().iter().next().unwrap().0;
        assert_eq!(
            sim.world
                .citizens()
                .get(id)
                .unwrap()
                .priority(Labors::MINING)
                .level(),
            5
        );
    }

    /// #116: a colony founded with the usual embark brings the picks and
    /// axes its miners and woodcutters need, so a marked tree is felled.
    #[test]
    fn a_standard_colony_fells_a_marked_tree_within_a_day() {
        let mut sim = new_sim(1, 4);
        let (sx, sy, _) = sim.world.map().size();
        let grown: Vec<Pos> = sim
            .world
            .trees()
            .iter()
            .filter(|(_, t)| t.grown())
            .map(|(&p, _)| p)
            .collect();
        let near = |p: &Pos| (p.x - sx / 2).abs() < 20 && (p.y - sy / 2).abs() < 20;
        let tree = *grown
            .iter()
            .find(|p| near(p))
            .expect("a grown tree near the start");
        sim.world.submit(Command::MarkTrees {
            area: Area::single(tree),
            on: true,
        });
        for _ in 0..sim::DAY_TICKS {
            sim.world.step();
        }
        assert!(
            !sim.world.trees().contains_key(&tree),
            "{tree:?} still stands"
        );
    }

    fn history_sim() -> Sim {
        let atlas = sim::Atlas::generate(5, 65);
        let plan = founding::Plan::standard(&atlas.people, 3);
        site_sim(&atlas, (30, 30), AREA, &plan)
    }

    #[test]
    fn the_history_is_reachable_by_clicking_and_opens_names() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::History))
        );
        let mut sim = history_sim();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::History));
        assert_eq!(view.panel, Some(Panel::History));
        let rows = side_rows(&sim, &view);
        let click = |rows: &[PanelRow], want: &str| {
            rows.iter()
                .flatten()
                .find_map(|(a, t)| (t.trim() == want).then_some(*a)?)
                .unwrap_or_else(|| panic!("no {want} button"))
        };
        dispatch(&mut view, &mut sim, click(&rows, "Realms"));
        assert_eq!(view.legends.page(), legends::Page::Realms);
        let rows = side_rows(&sim, &view);
        let realm = rows[3][0].0.expect("a realm name is a button");
        dispatch(&mut view, &mut sim, realm);
        assert!(matches!(
            view.legends.page(),
            legends::Page::Of(sim::Subject::Realm(_))
        ));
        let colony = side_rows(&sim, &view);
        assert!(colony.iter().any(|r| r.iter().any(|c| c.0.is_some())));
        view.act(Action::Back);
        assert_eq!(view.legends.page(), legends::Page::Realms);
        assert_eq!(view.panel, Some(Panel::History), "back steps one page");
        view.act(Action::Back);
        assert_eq!(view.panel, None, "then the panel closes");
        dispatch(&mut view, &mut sim, Action::Panel(Panel::History));
        dispatch(&mut view, &mut sim, Action::History(legends::Act::Close));
        assert_eq!(view.panel, None, "Close is a button too");
    }

    #[test]
    fn the_history_key_is_f8_and_the_colony_page_lists_its_own_founding() {
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F8, Action::Panel(Panel::History)))
        );
        let mut sim = history_sim();
        for _ in 0..2 * sim::DAY_TICKS {
            sim.world.step();
        }
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::History));
        dispatch(
            &mut view,
            &mut sim,
            Action::History(legends::Act::Go(legends::Page::Of(sim::Subject::Colony))),
        );
        let lines: Vec<String> = side_rows(&sim, &view)
            .iter()
            .map(|r| r.iter().map(|c| c.1.as_str()).collect::<String>())
            .collect();
        assert!(lines.iter().any(|l| l.contains("founded")), "{lines:?}");
    }

    #[test]
    fn the_date_label_is_big_plain_ascii() {
        let sim = new_sim(1, AREA);
        let label = hud::date_label(&sim.world);
        assert!(label.is_ascii());
        assert_eq!(
            label,
            format!("Spring {}, Year {}", sim.world.day(), sim.world.year())
        );
        assert!(!hud::top_line(&sim, &test_view()).contains("year"));
    }

    #[test]
    fn pause_and_speed_buttons_are_in_the_top_bar_and_work() {
        let actions: Vec<_> = CLOCK_BUTTONS.iter().map(|b| b.0).collect();
        for want in [
            Action::TogglePause,
            Action::Speed(0),
            Action::Speed(1),
            Action::Speed(2),
        ] {
            assert!(actions.contains(&want));
        }
        let fields: Vec<_> = FIELD_BUTTONS.iter().map(|b| b.0).collect();
        assert!(fields.contains(&Action::ZoomIn) && fields.contains(&Action::ZoomOut));
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        assert!(!sim.paused);
        dispatch(&mut view, &mut sim, Action::TogglePause);
        assert!(sim.paused);
        dispatch(&mut view, &mut sim, Action::TogglePause);
        assert!(!sim.paused);
        dispatch(&mut view, &mut sim, Action::TogglePause);
        dispatch(&mut view, &mut sim, Action::Speed(2));
        assert_eq!(sim.speed, 2);
        assert!(!sim.paused, "picking a speed resumes");
        dispatch(&mut view, &mut sim, Action::Speed(1));
        assert_eq!(sim.speed, 1);
    }

    #[test]
    fn zoom_buttons_queue_one_notch_each() {
        let mut view = test_view();
        view.act(Action::ZoomIn);
        view.act(Action::ZoomIn);
        view.act(Action::ZoomOut);
        assert_eq!(view.zoom_notches, 1.0);
        assert!(!view.active(Action::ZoomIn));
    }

    const STEP: f32 = 1.05;

    #[test]
    fn a_zoom_step_is_five_percent_and_keeps_the_pointer_tile_put() {
        let step = feel::Feel::default().step_factor();
        assert!((step - 1.05).abs() < 1e-6);
        let (scale, centre) = zoom_step(1.0, Vec2::ZERO, Vec2::ZERO, 1.0, step);
        assert!((scale - 1.0 / STEP).abs() < 1e-6);
        assert_eq!(centre, Vec2::ZERO);
        let (scale, _) = zoom_step(1.0, Vec2::ZERO, Vec2::ZERO, -1.0, step);
        assert!((scale - STEP).abs() < 1e-6);

        let (centre, offset) = (Vec2::new(100.0, -50.0), Vec2::new(200.0, 80.0));
        let before = centre + offset * 1.0;
        let (scale, moved) = zoom_step(1.0, centre, offset, 2.0, step);
        assert!(scale < 1.0);
        let after = moved + offset * scale;
        assert!((before - after).length() < 1e-3, "{before} {after}");
        let (scale, moved) = zoom_step(1.0, centre, offset, -2.0, step);
        assert!(scale > 1.0);
        assert!((before - (moved + offset * scale)).length() < 1e-3);
    }

    #[test]
    fn zoom_is_clamped_and_stops_moving_at_the_limit() {
        let o = Vec2::new(50.0, 50.0);
        let (scale, centre) = zoom_step(MIN_ZOOM, Vec2::ZERO, o, 3.0, STEP);
        assert_eq!(scale, MIN_ZOOM);
        assert_eq!(centre, Vec2::ZERO);
        let (scale, centre) = zoom_step(MAX_ZOOM, Vec2::ZERO, o, -3.0, STEP);
        assert_eq!(scale, MAX_ZOOM);
        assert_eq!(centre, Vec2::ZERO);
        let (scale, _) = zoom_step(1.0, Vec2::ZERO, Vec2::ZERO, 100.0, STEP);
        assert_eq!(scale, MIN_ZOOM);
    }

    #[test]
    fn mouse_lines_and_trackpad_pixels_both_make_notches() {
        let px = feel::Feel::default().trackpad_pixels as f32;
        assert_eq!(px, 40.0);
        assert_eq!(scroll_notches(1.0, MouseScrollUnit::Line, px), 1.0);
        assert_eq!(scroll_notches(-2.0, MouseScrollUnit::Line, px), -2.0);
        assert_eq!(scroll_notches(px, MouseScrollUnit::Pixel, px), 1.0);
        assert_eq!(scroll_notches(px / 4.0, MouseScrollUnit::Pixel, px), 0.25);
        assert_eq!(
            scroll_notches(5000.0, MouseScrollUnit::Pixel, px),
            MAX_NOTCHES_PER_FRAME
        );
        assert_eq!(
            scroll_notches(-50.0, MouseScrollUnit::Line, px),
            -MAX_NOTCHES_PER_FRAME
        );
        assert_eq!(
            scroll_notches(40.0, MouseScrollUnit::Pixel, 80.0),
            0.5,
            "a bigger setting is a slower trackpad"
        );
    }

    #[test]
    fn plus_and_minus_keys_zoom_by_a_notch_and_cancel_each_other() {
        assert_eq!(zoom_key_notches(true, false), 1.0);
        assert_eq!(zoom_key_notches(false, true), -1.0);
        assert_eq!(zoom_key_notches(true, true), 0.0);
        assert_eq!(zoom_key_notches(false, false), 0.0);
    }

    #[test]
    fn the_settings_panel_is_reachable_and_each_row_cycles_and_is_kept() {
        assert!(
            menu_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Settings))
        );
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F11, Action::Panel(Panel::Settings)))
        );
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let dir = std::env::temp_dir().join(format!("rl-settings-{}", std::process::id()));
        view.feel_dir = Some(dir.clone());
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Settings));
        assert_eq!(view.panel, Some(Panel::Settings));
        let rows = side_rows(&sim, &view);
        assert_eq!(rows[0][0].1, "Settings (F11)");
        assert_eq!(rows[1][0].1, "Zoom step: 5%");
        assert_eq!(rows[2][0].1, "Trackpad: 40 px a notch");
        let click = rows[1][2].0.expect("zoom step has a plus");
        dispatch(&mut view, &mut sim, click);
        assert_eq!(view.feel.zoom_step, 10);
        let click = rows[2][2].0.expect("trackpad has a plus");
        dispatch(&mut view, &mut sim, click);
        assert_eq!(view.feel.trackpad_pixels, 80);
        let back = rows[2][1].0.expect("trackpad has a minus");
        dispatch(&mut view, &mut sim, back);
        assert_eq!(view.feel.trackpad_pixels, 40);
        dispatch(&mut view, &mut sim, click);
        let rows = side_rows(&sim, &view);
        assert_eq!(rows[1][0].1, "Zoom step: 10%");
        assert_eq!(rows[2][0].1, "Trackpad: 80 px a notch");
        assert_eq!(feel::Feel::load(&dir), view.feel, "kept for next time");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_pointer_offset_is_from_the_centre_with_y_up() {
        let window = Vec2::new(800.0, 600.0);
        assert_eq!(pointer_offset(Vec2::new(400.0, 300.0), window), Vec2::ZERO);
        assert_eq!(
            pointer_offset(Vec2::new(500.0, 100.0), window),
            Vec2::new(100.0, 200.0)
        );
    }

    #[test]
    fn the_gather_zone_is_reachable_by_clicking_and_picks_ripe_berries() {
        assert_eq!(Tool::Gather(true).category(), Some(Category::Zones));
        assert_eq!(Tool::Gather(false).category(), Some(Category::Zones));
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let (bush, tree) = (Pos::new(8, 8, 10), Pos::new(9, 8, 10));
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        for (at, kind) in [
            (bush, sim::PlantKind::Berrybush),
            (tree, sim::PlantKind::Apple),
        ] {
            sim.world.submit(Command::PlantWild {
                at,
                kind,
                grown: true,
            });
        }
        sim.world.submit(Command::AddGoods {
            at: Pos::new(3, 2, 10),
            material: material::FOOD,
            amount: 40,
        });
        sim.world.submit(Command::AddGoods {
            at: Pos::new(4, 2, 10),
            material: material::DRINK,
            amount: 40,
        });
        sim.world.apply_pending();
        let mut view = test_view();
        view.act(Action::Category(Category::Zones));
        view.act(Action::Pick(Tool::Gather(true)));
        assert_eq!(view.tool, Tool::Gather(true));
        let area = Area::new(Pos::new(7, 7, 10), Pos::new(10, 9, 10));
        sim.world
            .submit(view.command(area).expect("the order acts on a drag"));
        sim.world.apply_pending();
        assert!(sim.world.gather_zone().contains(&bush));
        assert!(sim.world.gather_zone().contains(&tree));
        let mut picked = false;
        while sim.world.tick() < sim::SEASON_TICKS + 3_667 {
            sim.world.step();
            picked |= sim.world.stock(material::BERRIES) > 0;
        }
        let ripe = &sim.world.plants()[&bush];
        assert!(hud::plant_text(&sim.world, bush, ripe).contains("berry bush"));
        assert!(picked, "a citizen picked berries from the marked bush");
        let text = hud::plant_text(&sim.world, tree, &sim.world.plants()[&tree]);
        assert!(text.contains("apple tree"));
        while !sim.world.plants()[&tree].ripe {
            sim.world.step();
        }
        let text = hud::plant_text(&sim.world, tree, &sim.world.plants()[&tree]);
        assert!(
            text.contains("ripe") && text.contains("picked by climbing"),
            "{text}"
        );
        assert!(!text.contains("ladder"), "{text}");
        let mut up = String::new();
        while sim.world.season() == sim::Season::Summer && sim.world.stock(material::APPLES) == 0 {
            sim.world.step();
            for (id, c) in sim.world.citizens().iter() {
                if c.perch.is_some() {
                    up = hud::doing(&sim.world, id, c);
                }
            }
        }
        assert_eq!(up, "Up a tree");
        assert!(
            sim.world.stock(material::APPLES) > 0,
            "the apples were picked"
        );
        view.act(Action::Pick(Tool::Gather(false)));
        assert_eq!(view.tool, Tool::Gather(false));
        sim.world
            .submit(view.command(area).expect("acts on a drag"));
        sim.world.apply_pending();
        assert!(sim.world.gather_zone().is_empty());
    }

    #[test]
    fn squads_are_reachable_by_clicking() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Squads))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        for x in 0..2 {
            sim.world.submit(Command::SpawnCitizen {
                at: Pos::new(2 + x, 2, 10),
            });
        }
        sim.world.apply_pending();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Squads));
        assert_eq!(view.panel, Some(Panel::Squads));
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::New));
        sim.world.apply_pending();
        assert_eq!(sim.world.squads().len(), 1);
        view.squad = Some(0);
        let rows = side_rows(&sim, &view);
        let cells: Vec<Action> = rows.iter().flatten().filter_map(|c| c.0).collect();
        for want in [
            Action::Squad(squads::Edit::Remove),
            Action::Squad(squads::Edit::EquipAll),
            Action::Squad(squads::Edit::Schedule(squads::Pick::Train)),
            Action::Squad(squads::Edit::ClearOrder),
            Action::Tool(Tool::Squad(squads::Aim::Order)),
            Action::Tool(Tool::Squad(squads::Aim::Station)),
            Action::Edit(Field::SquadName),
        ] {
            assert!(cells.contains(&want), "{want:?} is a button");
        }
        let id = sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::Join(id)));
        sim.world.apply_pending();
        assert_eq!(sim.world.squad_of(id), Some(0));
        dispatch(
            &mut view,
            &mut sim,
            Action::Squad(squads::Edit::Schedule(squads::Pick::Train)),
        );
        sim.world.apply_pending();
        assert_eq!(sim.world.squads()[0].schedule, sim::Schedule::Train);
        view.act(Action::Tool(Tool::Squad(squads::Aim::Order)));
        let at = Pos::new(5, 5, 10);
        let order = view
            .command_in(Some(&sim.world), Area::single(at))
            .expect("the order tool acts on a click");
        sim.world.submit(order);
        sim.world.apply_pending();
        assert_eq!(sim.world.squads()[0].order, Some(sim::Order::Move(at)));
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::ClearOrder));
        sim.world.apply_pending();
        assert_eq!(sim.world.squads()[0].order, None);
        dispatch(&mut view, &mut sim, Action::Squad(squads::Edit::Remove));
        sim.world.apply_pending();
        assert!(sim.world.squads().is_empty());
    }

    #[test]
    fn burrows_are_reachable_by_clicking() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Burrows))
        );
        for on in [true, false] {
            assert!(
                CATEGORIES
                    .iter()
                    .flat_map(|c| c.2.iter())
                    .any(|t| t.0 == Tool::Burrow(on)),
                "burrow tool {on} has a button"
            );
        }
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(2, 2, 10),
        });
        sim.world.apply_pending();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Burrows));
        assert_eq!(view.panel, Some(Panel::Burrows));
        let rows = side_rows(&sim, &view);
        let new = rows
            .iter()
            .flatten()
            .find_map(|(a, _)| a.filter(|&a| a == Action::NewBurrow))
            .expect("New burrow is a button");
        dispatch(&mut view, &mut sim, new);
        sim.world.apply_pending();
        assert_eq!(sim.world.burrows().len(), 1);
        view.burrow = current_burrow(&sim.world, view.burrow);
        assert_eq!(view.burrow, Some(0));
        view.act(Action::Tool(Tool::Burrow(true)));
        let area = Area::single(Pos::new(2, 2, 10));
        let paint = view.command(area).expect("the paint tool acts on a drag");
        sim.world.submit(paint);
        sim.world.apply_pending();
        assert_eq!(sim.world.burrows()[&0].tiles.len(), 1);
        let rows = side_rows(&sim, &view);
        let held = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::CycleBurrow(_)) => c.0,
                _ => None,
            })
            .expect("each citizen row is a button");
        dispatch(&mut view, &mut sim, held);
        sim.world.apply_pending();
        let id = sim.world.citizens().iter().next().unwrap().0;
        assert_eq!(sim.world.citizens().get(id).unwrap().burrow, Some(0));
        let rows = side_rows(&sim, &view);
        let remove = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::RemoveBurrow(_)) => c.0,
                _ => None,
            })
            .expect("Remove is a button");
        dispatch(&mut view, &mut sim, remove);
        sim.world.apply_pending();
        assert!(sim.world.burrows().is_empty());
        assert_eq!(sim.world.citizens().get(id).unwrap().burrow, None);
    }

    #[test]
    fn the_fire_tools_are_buttons_and_light_and_put_out() {
        let area = Area::single(Pos::new(2, 2, 10));
        for on in [true, false] {
            assert!(
                CATEGORIES
                    .iter()
                    .flat_map(|c| c.2.iter())
                    .any(|t| t.0 == Tool::Fire(on)),
                "fire tool {on} has a button"
            );
            let mut view = test_view();
            view.act(Action::Tool(Tool::Fire(on)));
            assert_eq!(view.command(area), Some(Command::LightFire { area, on }));
        }
    }

    #[test]
    fn the_water_tools_are_buttons_and_pour_and_drain() {
        let area = Area::single(Pos::new(2, 2, 10));
        for on in [true, false] {
            assert!(
                CATEGORIES
                    .iter()
                    .flat_map(|c| c.2.iter())
                    .any(|t| t.0 == Tool::Water(on)),
                "water tool {on} has a button"
            );
            let mut view = test_view();
            view.act(Action::Tool(Tool::Water(on)));
            assert_eq!(view.command(area), Some(Command::PourWater { area, on }));
        }
    }

    #[test]
    fn no_two_bindings_share_a_key_and_modifier() {
        let mut seen = std::collections::BTreeSet::new();
        for &(when, key, ..) in &KEYS {
            assert!(seen.insert(format!("{when:?} {key:?}")), "{when:?} {key:?}");
        }
    }

    #[test]
    fn tool_buttons_carry_no_key_hints_whether_or_not_a_key_picks_them() {
        for &(tool, label) in CATEGORIES.iter().flat_map(|c| c.2.iter()) {
            let picks = |a: Action| a == Action::Tool(tool) || a == Action::Pick(tool);
            match KEYS.iter().find(|k| picks(k.2)) {
                Some(&(when, key, ..)) => {
                    let _ = (when, key);
                    assert!(!label.contains('('), "{label} carries a key hint");
                }
                None => assert!(!label.contains('('), "{label} names a key it lacks"),
            }
        }
    }

    #[test]
    fn every_tool_the_keys_reach_opens_its_category() {
        for &(_, _, action, _) in &KEYS {
            let (Action::Tool(_) | Action::Pick(_)) = action else {
                continue;
            };
            let mut view = test_view();
            for _ in 0..=PIECES.len() {
                view.act(action);
                assert!(
                    view.tool == Tool::Select || view.tool.category().is_some(),
                    "{:?} is on no toolbar row",
                    view.tool
                );
                assert_eq!(view.category, view.tool.category());
            }
        }
    }

    #[test]
    fn a_tool_button_picks_its_tool_where_the_key_cycles() {
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(BED)));
        view.act(Action::Pick(Tool::Build(BED)));
        assert_eq!(view.tool, Tool::Build(BED));
        view.act(Action::Tool(Tool::Build(BED)));
        assert_eq!(view.tool, Tool::Build(PIECES[1]));
    }

    #[test]
    fn the_material_button_opens_a_list_of_what_is_in_stock_and_a_click_picks_one() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let at = Pos::new(1, 1, SURFACE);
        let granite_block = sim::material::block_of(sim::material::GRANITE);
        for (material, amount) in [
            (sim::material::GRANITE, 7),
            (granite_block, 3),
            (sim::material::WOOD, 5),
            (sim::material::OAK, 4),
            (sim::material::FOOD, 9),
        ] {
            sim.world.submit(Command::AddGoods {
                at,
                material,
                amount,
            });
        }
        sim.world.apply_pending();
        view.act(Action::Pick(Tool::Build(Piece::Wall)));
        view.act(Action::OpenMaterials);
        assert_eq!(view.panel, Some(Panel::Materials));
        let rows = side_rows(&sim, &view);
        let text: Vec<String> = rows.iter().flatten().map(|(_, l)| l.clone()).collect();
        let joined = text.join("|");
        assert!(joined.contains("Any"), "{joined}");
        assert!(joined.contains("granite"), "{joined}");
        assert!(joined.contains("granite block"), "{joined}");
        assert!(joined.contains("wood"), "{joined}");
        assert!(joined.contains("oak wood"), "{joined}");
        assert!(!joined.contains("food"), "{joined}");
        let list = panels::materials::in_stock(&sim.world, None);
        assert!(list.contains(&(sim::material::GRANITE, 7)));
        assert!(list.contains(&(granite_block, 3)));
        assert_eq!(
            list.iter()
                .filter(|(m, _)| *m == sim::material::WOOD)
                .count(),
            1
        );
        let has_click = |a: Action| rows.iter().flatten().any(|(act, _)| *act == Some(a));
        assert!(has_click(Action::SetMaterial(None)));
        assert!(has_click(Action::SetMaterial(Some(granite_block))));
        dispatch(
            &mut view,
            &mut sim,
            Action::SetMaterial(Some(granite_block)),
        );
        assert_eq!(view.panel, None);
        assert_eq!(view.material_for(view.tool), Some(granite_block));
        let area = Area::single(at);
        assert_eq!(
            view.command(area),
            Some(Command::PlanWall {
                area,
                material: Some(granite_block)
            })
        );
        view.act(Action::OpenMaterials);
        let again = side_rows(&sim, &view);
        let chosen = again
            .iter()
            .flatten()
            .any(|(_, l)| l.contains("granite block (chosen)"));
        assert!(chosen);
        dispatch(&mut view, &mut sim, Action::SetMaterial(None));
        assert_eq!(view.material_for(view.tool), None);
    }

    #[test]
    fn a_door_takes_the_picked_material() {
        let mut view = test_view();
        let area = Area::single(Pos::new(1, 1, SURFACE));
        let kind = sim::MechKind::Door;
        view.act(Action::Pick(Tool::Build(Piece::Mechanism(kind))));
        assert_eq!(
            view.command(area),
            Some(Command::PlanMechanism { area, kind })
        );
        view.act(Action::SetMaterial(Some(sim::material::METAL)));
        assert_eq!(
            view.command(area),
            Some(Command::PlanMechanismOf {
                area,
                kind,
                material: Some(sim::material::METAL)
            })
        );
    }

    #[test]
    fn every_pick_in_the_build_menu_asks_again_and_starts_at_any() {
        let mut view = test_view();
        let area = Area::single(Pos::new(1, 1, SURFACE));
        let wall = Tool::Build(Piece::Wall);
        view.act(Action::Pick(wall));
        assert_eq!(view.panel, Some(Panel::Materials));
        assert_eq!(
            view.command(area),
            Some(Command::PlanWall {
                area,
                material: None
            }),
            "drawing with the page open is any"
        );
        view.act(Action::SetMaterial(Some(sim::material::GRANITE)));
        assert_eq!(view.panel, None);
        for _ in 0..2 {
            assert_eq!(
                view.command(area),
                Some(Command::PlanWall {
                    area,
                    material: Some(sim::material::GRANITE)
                })
            );
        }
        assert_eq!(
            view.picks_for(Tool::Build(Piece::Floor)),
            sim::Picks::Any,
            "another piece drawn without a pick, as from first person"
        );
        view.act(Action::Pick(wall));
        assert_eq!(view.panel, Some(Panel::Materials));
        assert_eq!(view.material_for(wall), None);
        view.act(Action::Back);
        assert_eq!(view.panel, None);
        assert_eq!(view.tool, wall, "closing leaves the tool in hand");
    }

    #[test]
    fn a_piece_with_no_raw_material_opens_no_page() {
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(Piece::Wall)));
        for piece in [
            BED,
            Piece::Furniture(Furniture::Chair),
            Piece::Furniture(Furniture::Table),
            Piece::Mechanism(sim::MechKind::Lever),
        ] {
            view.act(Action::Pick(Tool::Build(piece)));
            assert_eq!(view.panel, None, "{piece:?}");
        }
    }

    #[test]
    fn the_build_key_asks_as_a_click_does() {
        let mut view = test_view();
        view.act(Action::Tool(Tool::Build(BED)));
        assert_eq!(view.panel, None);
        view.act(Action::Tool(Tool::Build(BED)));
        assert_ne!(view.tool, Tool::Build(BED));
        assert_eq!(view.panel, Some(Panel::Materials));
        view.act(Action::Tool(Tool::Dig(DigKind::Floor)));
        assert_eq!(view.panel, None);
    }

    #[test]
    fn a_picked_material_goes_with_the_order() {
        let mut view = test_view();
        let area = Area::single(Pos::new(1, 1, SURFACE));
        let pick = sim::Picks::One(sim::material::OAK);
        for (piece, sent) in [
            (Piece::Ramp, area),
            (Piece::Stair, view.well_area(area)),
            (
                Piece::Furniture(Furniture::Workshop(WorkshopKind::Loom)),
                area,
            ),
            (Piece::Mechanism(sim::MechKind::Bridge), area),
        ] {
            view.act(Action::Pick(Tool::Build(piece)));
            view.act(Action::SetMaterial(Some(sim::material::OAK)));
            assert_eq!(
                view.command(area),
                Some(Command::PlanPiece {
                    area: sent,
                    piece,
                    materials: pick
                })
            );
        }
    }

    #[test]
    fn a_workshop_of_two_parts_asks_for_both() {
        let mut sim = new_sim(1, AREA);
        let at = Pos::new(1, 1, SURFACE);
        for material in [
            sim::material::OAK,
            sim::material::GRANITE,
            sim::material::COPPER_BAR,
        ] {
            sim.world.submit(Command::AddGoods {
                at,
                material,
                amount: 5,
            });
        }
        sim.world.apply_pending();
        let mut view = test_view();
        let piece = Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter));
        view.act(Action::Pick(Tool::Build(piece)));
        let rows = side_rows(&sim, &view);
        let listed = |a: Action| rows.iter().flatten().any(|(act, _)| *act == Some(a));
        assert!(listed(Action::SetMaterial(Some(sim::material::OAK))));
        assert!(listed(Action::SetMaterial(Some(sim::material::COPPER_BAR))));
        assert!(!listed(Action::SetMaterial(Some(sim::material::GRANITE))));
        assert!(listed(Action::PartAny(0)) && listed(Action::PartAny(1)));
        view.act(Action::SetMaterial(Some(sim::material::COPPER_BAR)));
        assert_eq!(view.panel, Some(Panel::Materials), "one part left");
        view.act(Action::SetMaterial(Some(sim::material::OAK)));
        assert_eq!(view.panel, None);
        let picks = sim::Picks::Two(sim::material::OAK, sim::material::COPPER_BAR);
        assert_eq!(view.picks_for(view.tool), picks);
        assert_eq!(
            systems::bar_label(&sim, &view, Action::OpenMaterials),
            Some(format!(
                "Material: {}, {}",
                render::material_name(sim::material::OAK),
                render::material_name(sim::material::COPPER_BAR)
            ))
        );
        view.act(Action::OpenMaterials);
        view.act(Action::PartAny(0));
        view.act(Action::PartAny(1));
        assert_eq!(view.panel, None);
        assert_eq!(view.picks_for(view.tool), sim::Picks::Any);
    }

    #[test]
    fn no_two_parts_of_a_piece_take_the_same_material() {
        for piece in
            tools::PIECES
                .into_iter()
                .chain([Piece::Wall, Piece::Floor, Piece::Stair, Piece::Ramp])
        {
            let cost = piece.cost();
            assert!(cost.len() <= 2, "{piece:?}");
            if let [a, b] = cost {
                assert!(
                    !a.materials.iter().any(|m| b.materials.contains(m)),
                    "{piece:?}"
                );
            }
        }
    }

    #[test]
    fn stamps_keep_their_own_material() {
        let mut view = test_view();
        view.act(Action::Pick(Tool::Stamp));
        assert_eq!(view.panel, None);
        view.act(Action::SetMaterial(Some(sim::BUILD_MATERIALS[0])));
        view.act(Action::Pick(Tool::Build(Piece::Wall)));
        assert_eq!(
            view.material_for(Tool::Stamp),
            Some(sim::BUILD_MATERIALS[0])
        );
        assert_eq!(
            view.material_for(Tool::FillArea),
            Some(sim::BUILD_MATERIALS[0])
        );
        assert!(view::has_choice(Tool::FillArea));
        assert!(!view::has_choice(Tool::Select));
    }

    #[test]
    fn the_material_button_shows_only_for_tools_with_a_material() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        assert!(!view.shown(&sim.world, Action::OpenMaterials));
        view.act(Action::Pick(Tool::Build(BED)));
        assert!(!view.shown(&sim.world, Action::OpenMaterials));
        view.act(Action::Pick(Tool::Build(Piece::Floor)));
        assert!(view.shown(&sim.world, Action::OpenMaterials));
        let label = |view: &View| systems::bar_label(&sim, view, Action::OpenMaterials);
        assert_eq!(label(&view).as_deref(), Some("Material: any"));
        view.act(Action::SetMaterial(Some(sim::BUILD_MATERIALS[0])));
        assert_eq!(
            label(&view),
            Some(format!(
                "Material: {}",
                render::material_name(sim::BUILD_MATERIALS[0])
            ))
        );
    }

    #[test]
    fn the_tile_text_gives_the_material_and_its_sturdiness() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        let (sx, sy, sz) = sim.world.map().size();
        let found = Area::new(Pos::new(0, 0, 0), Pos::new(sx - 1, sy - 1, sz - 1))
            .positions()
            .find(|&p| {
                sim.world
                    .map()
                    .get(p)
                    .is_some_and(|t| t.revealed() && t.shape() == sim::Shape::Floor)
            })
            .expect("a revealed floor");
        view.hover = Some(found);
        let text = hud::hover_text(&sim, &view).to_lowercase();
        let m = sim.world.map().get(found).unwrap().material();
        let want = format!("sturdiness {}", sim::material::sturdiness(m));
        assert!(text.contains(&want), "{text}");
        assert!(text.contains(render::material_name(m)), "{text}");
    }

    #[test]
    fn options_show_only_while_the_tool_uses_them() {
        let world = new_sim(1, AREA).world;
        let mut view = test_view();
        let mine = Action::Pick(Tool::Dig(DigKind::Floor));
        assert!(!view.shown(&world, mine));
        assert!(!view.shown(&world, Action::PriorityCycle));
        view.act(Action::Category(Category::Dig));
        assert!(view.shown(&world, mine));
        assert!(!view.shown(&world, Action::Pick(Tool::Stamp)));

        view.act(mine);
        for a in [
            Action::PriorityCycle,
            Action::CycleSelect,
            Action::ToggleBlueprint,
            Action::ToggleBrush,
        ] {
            assert!(view.shown(&world, a), "{a:?}");
        }
        assert!(!view.shown(&world, Action::RotateStamp));
        assert!(!view.shown(&world, Action::CycleHousing));

        view.act(Action::Pick(Tool::Build(BED)));
        assert!(!view.shown(&world, Action::PriorityCycle));
        assert!(view.shown(&world, Action::ToggleBrush));

        view.act(Action::Tool(Tool::Stamp));
        assert!(view.shown(&world, Action::RotateStamp));
        assert!(view.shown(&world, Action::PriorityCycle));
        assert!(!view.shown(&world, Action::CycleSelect));
        assert!(!view.shown(&world, Action::ToggleBrush));

        view.act(Action::Pick(Tool::Zone(None)));
        assert!(view.shown(&world, Action::CycleHousing));

        let doctor = Action::ToggleDoctor;
        assert!(!view.shown(&world, doctor));
        view.selected = world.citizens().iter().next().map(|(id, _)| id);
        assert!(view.shown(&world, doctor));

        view.act(Action::Category(Category::Zones));
        assert_eq!(view.category, None);
        assert!(!view.shown(&world, Action::Pick(Tool::Zone(None))));
    }

    #[test]
    fn the_selected_citizen_reads_as_an_elder_past_old_age() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let (id, c) = sim.world.citizens().iter().next().unwrap();
        let born = sim.world.people().get(c.person.unwrap()).born;
        view.selected = Some(id);
        let mut people = sim.world.people().clone();
        people.year = born + sim::Folk::Men.old_age() - 1;
        sim.world.set_people(people.clone());
        assert!(!hud::info_text(&sim, &view).contains("elder"));
        people.year += 1;
        sim.world.set_people(people);
        let info = hud::info_text(&sim, &view);
        assert!(
            info.contains(&format!("Human, {}, elder", sim::Folk::Men.old_age())),
            "{info}"
        );
    }

    #[test]
    fn a_child_reads_as_one_and_labors_past_their_age_read_too_young() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let (id, c) = sim.world.citizens().iter().next().unwrap();
        let born = sim.world.people().get(c.person.unwrap()).born;
        view.selected = Some(id);
        let label = |sim: &Sim, labor| labor_label(&sim.world, id, labor).unwrap();
        assert_eq!(label(&sim, Labors::MINING), "Mining 4");
        assert_eq!(label(&sim, Labors::HUNTING), "Hunting off");
        let mut people = sim.world.people().clone();
        people.year = born + sim::Folk::Men.hauling_age();
        sim.world.set_people(people.clone());
        let info = hud::info_text(&sim, &view);
        assert!(
            info.contains(&format!("Human, {}, child", sim::Folk::Men.hauling_age())),
            "{info}"
        );
        assert_eq!(label(&sim, Labors::MINING), "Mining (young)");
        assert_eq!(label(&sim, Labors::HAULING), "Hauling 4");
        assert_eq!(label(&sim, Labors::FARMING), "Farming (young)");
        people.year = born;
        sim.world.set_people(people);
        assert!(hud::info_text(&sim, &view).contains("Human, 0, baby"));
        assert_eq!(label(&sim, Labors::HAULING), "Hauling (young)");
    }

    #[test]
    fn a_baby_sprite_follows_the_carrier_and_changes_when_the_child_grows() {
        let mut sim = new_sim(1, AREA);
        let mut people = sim.world.people().clone();
        let (mother, p, baby) = {
            let mut founders = sim.world.citizens().iter();
            let (mother, carrier) = founders.next().unwrap();
            let (_, father) = founders.next().unwrap();
            let baby = people.birth(
                carrier.person.unwrap(),
                father.person,
                &mut sim::Rng::new(1),
            );
            (mother, carrier.pos, baby)
        };
        sim.world.set_people(people);
        sim.world.submit(Command::SpawnPerson {
            at: p,
            person: baby,
        });
        sim.world.apply_pending();
        let baby = sim.world.citizens().iter().last().unwrap().0;
        assert_eq!(sim.world.baby_carrier(baby), Some(mother));
        let size = sim.world.map().size();

        let mut view = test_view();
        view.z = p.z;
        let look = citizen_look_now(&sim.world, baby, sim.world.citizens().get(baby).unwrap());
        let mut app = App::new();
        app.insert_resource(Looks {
            people: people_art::PeopleArt::new(Box::new(render::Baked::new())),
            animals: Vec::new(),
            monsters: HashMap::new(),
            layouts: default(),
        })
        .init_resource::<Assets<Image>>()
        .insert_resource(sim)
        .insert_resource(view)
        .add_systems(Update, sync_citizens);
        app.update();
        // The strip of the baby's look at a stage, from the side its
        // sprite is seen.
        let strip = |app: &mut App, sprite: Entity, stage| {
            let way = app.world().get::<Glide>(sprite).unwrap().way;
            let look = CitizenLook {
                stage,
                facing: people_art::shown(way, false, 0).0,
                ..look
            };
            app.world_mut()
                .resource_scope(|world, mut looks: Mut<Looks>| {
                    looks
                        .people
                        .citizen(look, &mut world.resource_mut::<Assets<Image>>())
                })
        };

        let world = app.world_mut();
        let mut sprites = world.query::<(Entity, &CitizenSprite, &Sprite, &Transform)>();
        let mother_entity = sprites
            .iter(world)
            .find(|(_, id, ..)| id.0 == mother)
            .unwrap()
            .0;
        let baby_entity = sprites
            .iter(world)
            .find(|(_, id, ..)| id.0 == baby)
            .unwrap()
            .0;
        let shown = world.get::<Sprite>(baby_entity).unwrap().image.clone();
        // A carried baby faces the way its carrier does.
        assert_eq!(shown, strip(&mut app, mother_entity, LifeStage::Baby));
        let world = app.world_mut();

        let from = p.offset(1, 0, 0);
        let spot = |p: Pos| motion::spot(render::tile_center(size, p.x, p.y), Who::citizen(mother));
        let mut walking = Glide::standing(from, spot(from));
        walking.follow(p, spot(p), 0.0, MOVE_TICKS as f32);
        *world.get_mut::<Glide>(mother_entity).unwrap() = walking;
        world.resource_mut::<Sim>().accumulator = 1.0;
        app.update();

        let world = app.world_mut();
        let mother_at = world.get::<Transform>(mother_entity).unwrap().translation;
        let baby_at = world.get::<Transform>(baby_entity).unwrap().translation;
        assert_eq!(
            baby_at.truncate(),
            mother_at.truncate() + Vec2::new(-7.0, 0.0)
        );
        assert!(baby_at.z > mother_at.z);
        assert!(world.get::<Sprite>(baby_entity).unwrap().flip_x);

        let sim = &mut *world.resource_mut::<Sim>();
        let mut people = sim.world.people().clone();
        people.year += 1;
        sim.world.set_people(people);
        app.update();
        let shown = app
            .world()
            .get::<Sprite>(baby_entity)
            .unwrap()
            .image
            .clone();
        assert_eq!(shown, strip(&mut app, baby_entity, LifeStage::Child));
    }

    #[test]
    fn births_couples_and_losses_make_the_news() {
        let sim = new_sim(1, AREA);
        let w = &sim.world;
        let mut ids = w.citizens().iter().map(|(id, _)| id);
        let (a, b) = (ids.next().unwrap(), ids.next().unwrap());
        let name = |id| hud::citizen_name(w, w.citizens().get(id).unwrap());
        let at = Pos::new(1, 2, 3);
        assert_eq!(
            life_news(w, &Event::Paired { a, b }).unwrap(),
            format!("{} and {} are now partners", name(a), name(b))
        );
        assert_eq!(
            life_news(
                w,
                &Event::CitizenBorn {
                    citizen: a,
                    mother: b,
                    at
                }
            )
            .unwrap(),
            format!("{} was born to {} at (1, 2, 3)", name(a), name(b))
        );
        assert_eq!(
            life_news(w, &Event::CitizenSpiritedAway { citizen: a, at }).unwrap(),
            "A child was spirited away by a higher power at (1, 2, 3)"
        );
        assert_eq!(
            life_news(
                w,
                &Event::CitizenDied {
                    citizen: a,
                    at,
                    cause: sim::Death::OldAge
                }
            )
            .unwrap(),
            "A citizen died of old age at (1, 2, 3)"
        );
        assert_eq!(life_news(w, &Event::ColonyLost), None);
    }

    #[test]
    fn a_citizen_list_click_selects_and_centres_on_them() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Citizens));
        assert_eq!(view.panel, Some(Panel::Citizens));
        let lines = panel_lines(&sim, Panel::Citizens);
        assert_eq!(lines.len(), START_CITIZENS as usize + 1);
        let first = sim.world.citizens().iter().find(|(_, c)| c.arrived == 0);
        let person = first.and_then(|(_, c)| c.person).expect("a person");
        let name = sim.world.people().get(person).name();
        assert!(
            lines[1].1.starts_with(&format!("{name}: ")),
            "{}",
            lines[1].1
        );
        let Some(click @ Action::SelectCitizen(id)) = lines[2].0 else {
            panic!("{:?}", lines[2]);
        };
        dispatch(&mut view, &mut sim, click);
        let pos = sim.world.citizens().get(id).expect("alive").pos;
        assert_eq!(view.selected, Some(id));
        assert_eq!((view.look_at, view.z), (Some(pos), pos.z));
        let c = sim.world.citizens().get(id).unwrap();
        let p = sim.world.people().get(c.person.unwrap());
        let info = hud::info_text(&sim, &view);
        let head = format!("{}\nHuman, {}", p.name(), p.age(sim.world.year()));
        assert!(info.contains(&head), "{info}");
        let kin = hud::kin_line(&sim.world, c).unwrap();
        assert!(
            info.contains(&kin.replacen(", partner of ", "\nPartner: ", 1)),
            "{info}"
        );
        let skills = hud::skills_line(c);
        assert!(
            skills.starts_with("Skills: ") && info.contains(skills.trim_start_matches("Skills: ")),
            "{info}"
        );
        let mother = sim.world.people().get(p.mother.unwrap()).name();
        let child = if p.sex == sim::Sex::Female {
            "Daughter"
        } else {
            "Son"
        };
        assert!(
            kin.starts_with(&format!("{child} of {mother} and ")),
            "{kin}"
        );
        view.hover = Some(pos);
        assert!(hud::info_text(&sim, &view).contains(&format!(
            "{} ({})",
            p.name(),
            p.age(sim.world.year())
        )));
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Stock));
        assert_eq!(view.panel, Some(Panel::Stock));
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Stock));
        assert_eq!(view.panel, None);
    }

    #[test]
    fn the_top_line_counts_food_and_drink_by_what_relieves_each_need() {
        let mut sim = new_sim(1, AREA);
        let at = Pos::new(2, 2, SURFACE);
        sim.world.submit(Command::AddGoods {
            at,
            material: material::MEAL,
            amount: 7,
        });
        sim.world.apply_pending();
        let view = test_view();
        let sum = |sim: &Sim, need: Need| -> u32 {
            need.relief().iter().map(|&m| sim.world.stock(m)).sum()
        };
        let (food, drink) = (sum(&sim, Need::Hunger), sum(&sim, Need::Thirst));
        assert_ne!(food, drink);
        let line = hud::top_line(&sim, &view);
        assert!(line.contains(&format!("Food {food} ")), "{line}");
        assert!(line.contains(&format!("Drink {drink} ")), "{line}");
        assert!(
            line.contains(&format!("{START_CITIZENS} citizens ")),
            "{line}"
        );
        assert!(!line.contains('\n'));
    }

    #[test]
    fn the_info_box_is_empty_until_there_is_something_to_say() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        assert_eq!(hud::info_text(&sim, &view), "");
        view.hover = Some(Pos::new(3, 3, SURFACE));
        let text = hud::info_text(&sim, &view);
        assert!(!text.is_empty() && !text.contains("(3, 3"), "{text}");
        view.debug = true;
        let text = hud::info_text(&sim, &view);
        assert!(
            text.contains(&format!("Debug: tile 3, 3, {SURFACE}")),
            "{text}"
        );
        view.debug = false;
        view.hover = None;
        view.act(Action::Pick(Tool::Build(BED)));
        assert_eq!(hud::info_text(&sim, &view), Tool::Build(BED).name());
    }

    /// Open ground with nobody and nothing on it.
    fn bare_tile(world: &World) -> Pos {
        let (w, h, _) = world.map().size();
        (0..h)
            .flat_map(|y| (0..w).map(move |x| Pos::new(x, y, SURFACE)))
            .find(|&p| {
                world.map().walkable(p)
                    && world.items_at(p).is_empty()
                    && !world.piles().contains_key(&p)
                    && !world.citizens().iter().any(|(_, c)| c.pos == p)
                    && !world.animals().iter().any(|(_, a)| a.pos == p)
                    && !world.furniture().contains_key(&p)
            })
            .expect("open ground")
    }

    #[test]
    fn each_metals_items_name_it_on_the_map_and_in_the_tile_text() {
        for (m, word) in [
            (material::COPPER_BAR, "copper"),
            (material::TIN_BAR, "tin"),
            (material::IRON_BAR, "iron"),
            (material::BRONZE_BAR, "bronze"),
            (material::STEEL_BAR, "steel"),
            (material::METAL, "metal"),
        ] {
            let mut sim = new_sim(1, AREA);
            let at = bare_tile(&sim.world);
            sim.world.submit(Command::AddItem {
                at,
                kind: sim::ItemKind::Helm,
                material: m,
            });
            sim.world.apply_pending();
            assert_eq!(render::made_of(m), word);
            let mut view = test_view();
            view.hover = Some(at);
            let item = sim.world.items_at(at)[0];
            let quality = sim.world.items().get(item).expect("made").quality;
            let want = format!("{} {word} helm", names::quality_name(quality));
            let hover = ui::map::hover_lines(&sim, &view);
            assert_eq!(hover[0].text, want);
            let tile = hud::info_text(&sim, &view);
            assert!(tile.to_lowercase().contains(&want), "{tile}");
        }
    }

    #[test]
    fn a_strangers_body_says_who_it_was_and_a_click_lists_them() {
        let mut sim = fps::body_shots::hall();
        let strangers: Vec<(sim::PersonId, Pos)> = (sim.world.remains().iter())
            .filter(|&(&who, _)| sim.world.is_stranger(who))
            .map(|(&who, r)| (who, r.pos))
            .collect();
        assert!(strangers.len() > 4);
        let mut view = test_view();
        for &(who, at) in &strangers {
            view.hover = Some(at);
            let person = sim.world.people().get(who);
            let what = if sim.world.only_bones(who) {
                "bones"
            } else {
                "body"
            };
            let want = format!("{what} of {} (died in year", person.name());
            let text = hud::hover_text(&sim, &view);
            assert!(text.to_lowercase().contains(&want.to_lowercase()), "{text}");
            assert!(text.contains(person.folk.name()), "{text}");
            let page = hud::SitePage::Bodies(at);
            let lines = pages::site_page_lines(&sim.world, &view, page);
            assert_eq!(lines.len(), 2, "one body and the way back");
            assert!(lines[0].1.to_lowercase().contains(&want.to_lowercase()));
        }

        let (&full, _) = (sim.world.pits().iter())
            .find(|(_, held)| held.len() == sim::PIT_HOLDS)
            .expect("a full tile");
        view.hover = Some(full);
        let text = hud::hover_text(&sim, &view).to_lowercase();
        assert!(text.contains("8 of 8 buried here"), "{text}");
        let (zone, _) = sim.world.zone_at(full).expect("the pit");
        let page = hud::SitePage::Zone(zone);
        let lines = pages::site_page_lines(&sim.world, &view, page);
        assert!(
            lines.iter().any(|l| l.1.starts_with("Buried: ")),
            "{lines:?}"
        );

        // A raid's dead on one tile are counted, not all named.
        let heap = strangers[0].1;
        for &(who, _) in &strangers[1..] {
            sim.world.put_stranger_for_tests(who, heap, false);
        }
        view.hover = Some(heap);
        let text = hud::hover_text(&sim, &view);
        assert_eq!(text.matches("(died in year").count(), 3, "{text}");
        assert!(
            text.contains(&format!("and {} more", strangers.len() - 3)),
            "{text}"
        );
    }

    #[test]
    fn a_statue_says_what_it_shows_standing_and_lying() {
        let hall = || {
            let map = Map::layered(1, 1, FLAT_DEPTH, SURFACE, &mut sim::Rng::new(1));
            Sim::running(World::new(map))
        };
        let mut sim = hall();
        let at = bare_tile(&sim.world);
        let shows = sim::Likeness::Person(sim::Folk::Dwarf, sim::Pose::Ruling);
        let mut view = test_view();
        view.hover = Some(at);
        let item = (sim.world).lay_statue_for_tests(at, material::MARBLE, shows, 0);
        let line = sim.world.statue(item).expect("carved").line.clone();
        let told = |sim: &Sim| hud::hover_text(sim, &view);
        let lying = told(&sim);
        assert!(
            lying.contains(&format!("marble statue ({line})")),
            "{lying}"
        );
        let mut sim = hall();
        sim.world
            .put_statue_for_tests(at, material::MARBLE, shows, 0);
        let line = sim.world.statue_at(at).expect("set up").line.clone();
        let text = told(&sim);
        let row = text.lines().find(|l| l.contains(&line));
        let row = row.unwrap_or_else(|| panic!("{text}"));
        assert!(
            row.starts_with("Statue (") && row.contains("marble"),
            "{row}"
        );
    }

    #[test]
    fn the_stock_panel_lists_each_metals_bars() {
        let mut sim = new_sim(1, AREA);
        let at = bare_tile(&sim.world);
        for (material, amount) in [
            (material::TIN_BAR, 3),
            (material::IRON_BAR, 4),
            (material::BRONZE_BAR, 2),
            (material::STEEL_BAR, 5),
            (material::CHARCOAL, 6),
        ] {
            sim.world.submit(Command::AddGoods {
                at,
                material,
                amount,
            });
        }
        sim.world.apply_pending();
        let rows = stock_page(&sim).flatten();
        for (name, m) in [
            ("Tin", material::TIN_BAR),
            ("Iron", material::IRON_BAR),
            ("Bronze", material::BRONZE_BAR),
            ("Steel", material::STEEL_BAR),
            ("Charcoal", material::CHARCOAL),
            ("Metal", material::METAL),
        ] {
            let n = sim.world.counted(sim.world.stock(m)).to_string();
            assert!(
                rows.iter()
                    .any(|r| r.len() == 2 && r[0].1 == name && r[1].1 == n),
                "{name}: {rows:?}"
            );
        }
    }

    #[test]
    fn the_stock_panel_sums_both_kinds_of_seed() {
        let sim = new_sim(1, AREA);
        let seeds: u32 = sim::CropKind::ALL
            .into_iter()
            .map(|k| sim.world.stock(k.seed()))
            .sum();
        assert!(seeds > 0);
        let rows = stock_page(&sim).flatten();
        let seeds = sim.world.counted(seeds).to_string();
        assert!(
            rows.iter()
                .any(|r| r.len() == 2 && r[0].1 == "Seeds" && r[1].1 == seeds),
            "{rows:?}"
        );
    }

    #[test]
    fn every_ledger_good_is_in_one_category_and_food_holds_only_food_and_drink() {
        let mut seen = std::collections::BTreeSet::new();
        for (_, goods) in panels::LEDGER {
            for (_, ms) in *goods {
                for &m in *ms {
                    assert!(seen.insert(m), "material {m} is in two places");
                }
            }
        }
        let (_, food) = panels::LEDGER[0];
        let eaten: Vec<_> = Need::ALL.iter().flat_map(|n| n.relief()).collect();
        for (name, ms) in food {
            assert!(ms.iter().all(|m| eaten.contains(&m)), "{name} is not food");
        }
        for name in ["Wool", "Cloth", "Planks", "Ink", "Hay", "Seeds"] {
            assert!(!food.iter().any(|(n, _)| *n == name), "{name} is not food");
            let all = panels::LEDGER.iter().flat_map(|(_, g)| g.iter());
            assert!(all.into_iter().any(|(n, _)| *n == name), "{name} listed");
        }
    }

    #[test]
    fn the_citizens_page_reads_back_as_the_old_rows() {
        let sim = new_sim(1, AREA);
        let world = &sim.world;
        assert!(world.citizens().len() <= panels::ATTENTION_ABOVE);
        let rows = citizens_page(world, false, "", None).flatten();
        let mut old = vec![vec![(None, "Citizens (F2)".to_string())]];
        old.push(vec![sort_cell(false)]);
        let lines = hud::citizen_lines(world, false);
        old.extend(
            lines
                .into_iter()
                .map(|(id, l)| vec![(Some(Action::SelectCitizen(id)), l)]),
        );
        let mut flat = rows.clone();
        flat.remove(2);
        assert_eq!(flat, old);
        assert_eq!(rows[2][0].0, Some(Action::Edit(Field::CitizenFilter)));
        let name = old[2][0].1.split(':').next().unwrap().to_lowercase();
        let found = citizens_page(world, false, &name, None).flatten();
        assert!(found.len() > 3 && found.len() < rows.len() + 1, "{found:?}");
        assert!(
            found
                .iter()
                .any(|r| r[0].0 == Some(Action::ClearFilter) || r.len() > 1)
        );
        let none = citizens_page(world, false, "zzzz", None).flatten();
        assert_eq!(none.last().unwrap()[0].1, "No one matches");
    }

    #[test]
    fn the_citizen_list_leads_with_attention_only_above_twenty() {
        assert!(!panels::sorts_by_attention(20, false));
        assert!(panels::sorts_by_attention(21, false));
        assert!(panels::sorts_by_attention(5, true));
        assert!(!panels::sorts_by_attention(21, true));
    }

    #[test]
    fn old_rows_wrapped_in_a_page_read_back_the_same() {
        let rows = vec![
            vec![(None, "Title".to_string())],
            vec![
                (Some(Action::NextZoomStep), "a".to_string()),
                (None, "b".to_string()),
            ],
        ];
        assert_eq!(ui::Page::from_rows(rows.clone()).flatten(), rows);
        let stepper = ui::widgets::stepper("Size", Action::ZoomOut, Action::ZoomIn);
        let flat = ui::Page {
            blocks: vec![stepper],
        }
        .flatten();
        assert_eq!(
            flat[0].iter().map(|c| c.1.as_str()).collect::<Vec<_>>(),
            ["Size", "-", "+"]
        );
    }

    #[test]
    fn the_help_lists_every_binding() {
        let help: Vec<String> = help_page(&KEYS, "", None)
            .flatten()
            .into_iter()
            .map(|row| {
                row.iter()
                    .map(|c| c.1.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        let has = |key: &str, what: &str| help.iter().any(|r| r.contains(key) && r.contains(what));
        for &(_, key, _, what) in &KEYS {
            assert!(has(&key_name(key), what), "{what}");
        }
        for (key, what) in OTHER_KEYS {
            assert!(has(key, what), "{what}");
        }
    }

    fn scratch_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ring-legends-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Renders the surface and the level below a short-played colony to
    /// raw RGBA files, for looking at the art without opening a window.
    /// `cargo test -p game preview -- --ignored`
    #[test]
    #[ignore]
    fn preview() {
        let mut sim = new_sim(1, AREA);
        let (sx, sy, _) = sim.world.map().size();
        let (cx, cy) = (sx / 2, sy / 2);
        let w = &mut sim.world;
        w.submit(Command::Designate {
            area: Area::single(Pos::new(cx + 6, cy, SURFACE)),
            order: DigOrder::new(DigKind::Stair),
        });
        w.submit(Command::Designate {
            area: Area::single(Pos::new(cx + 6, cy, SURFACE - 1)),
            order: DigOrder::new(DigKind::Stair),
        });
        w.submit(Command::Designate {
            area: Area::new(
                Pos::new(cx + 2, cy - 4, SURFACE - 1),
                Pos::new(cx + 12, cy + 3, SURFACE - 1),
            ),
            order: DigOrder::new(DigKind::Floor),
        });
        w.submit(Command::SetStockpile {
            area: Area::new(
                Pos::new(cx - 6, cy + 4, SURFACE),
                Pos::new(cx - 2, cy + 7, SURFACE),
            ),
            on: true,
        });
        w.submit(Command::SetFarm {
            area: Area::new(
                Pos::new(cx - 12, cy - 6, SURFACE),
                Pos::new(cx - 6, cy - 2, SURFACE),
            ),
            on: true,
        });
        for _ in 0..2_500 {
            sim.world.step();
        }
        let world = &sim.world;
        use render::Art;
        let art = render::Baked::new();
        let (tile, sprite) = (art.px() as usize, art.sprite_px());
        let side = tile * sx as usize;
        for z in [SURFACE, SURFACE - 1] {
            let mut out = vec![0; side * side * 4];
            render::draw_level(&art, world.map(), &level_decor(world, z, true), z, &mut out);
            let mut stamp = |at: Pos, rgba: &[u8]| {
                if at.z != z {
                    return;
                }
                for (i, px) in rgba.chunks(4).enumerate() {
                    if px[3] == 0 {
                        continue;
                    }
                    let (x, y) = (i % sprite, i / sprite);
                    let o = ((at.y as usize * tile + y) * side + at.x as usize * tile + x) * 4;
                    out[o..o + 4].copy_from_slice(px);
                }
            };
            for (id, c) in world.citizens().iter() {
                stamp(c.pos, &art.citizen(citizen_look_now(world, id, c)));
            }
            for (_, a) in world.animals().iter() {
                stamp(a.pos, &art.animal(a.species, a.tame()));
            }
            std::fs::write(format!("/tmp/rl_preview_{z}.rgba"), out).unwrap();
        }
    }

    #[test]
    fn the_level_buttons_are_beside_the_level_field_and_step_and_clamp() {
        let actions: Vec<_> = FIELD_BUTTONS.iter().map(|b| b.0).collect();
        let at = |a| actions.iter().position(|&x| x == a).unwrap();
        let level = at(Action::Edit(Field::Level));
        assert_eq!(at(Action::LevelDown) + 1, level);
        assert_eq!(at(Action::LevelUp), level + 1);
        let labels: Vec<_> = FIELD_BUTTONS.iter().map(|b| b.1).collect();
        assert_eq!((labels[level - 1], labels[level + 1]), ("z - 1", "z + 1"));
        let mut sim = new_sim(1, AREA);
        let top = sim.world.map().size().2 - 1;
        let mut view = test_view();
        view.z = 5;
        dispatch(&mut view, &mut sim, Action::LevelUp);
        assert_eq!(view.z, 6);
        dispatch(&mut view, &mut sim, Action::LevelDown);
        dispatch(&mut view, &mut sim, Action::LevelDown);
        assert_eq!(view.z, 4);
        view.z = 0;
        dispatch(&mut view, &mut sim, Action::LevelDown);
        assert_eq!(view.z, 0);
        view.z = top;
        dispatch(&mut view, &mut sim, Action::LevelUp);
        assert_eq!(view.z, top);
        assert!(!view.active(Action::LevelUp) && !view.active(Action::LevelDown));
    }

    #[test]
    fn built_pieces_and_plans_above_show_as_ghosts_and_markers_on_other_levels() {
        let mut sim = world_sim();
        let wall = sim::Tile::new(sim::material::STONE, sim::Shape::Wall);
        let mut map = sim::Map::new(1, 1, 1, wall);
        for (x, y) in (0..6).flat_map(|x| (0..4).map(move |y| (x, y))) {
            map.set(
                Pos::new(x, y, 5),
                sim::Tile::new(sim::material::STONE, sim::Shape::Floor),
            );
        }
        let built = |m, shape| sim::Tile::new(m, shape).with_revealed(true);
        map.set(
            Pos::new(1, 1, 6),
            built(sim::material::BLOCK, sim::Shape::Wall),
        );
        map.set(
            Pos::new(2, 1, 6),
            built(sim::material::WOOD, sim::Shape::Floor),
        );
        map.set(
            Pos::new(3, 1, 6),
            built(sim::material::WOOD, sim::Shape::Stair),
        );
        map.reveal_from([Pos::new(0, 0, 5)]);
        sim.world = World::new(map);
        for at in [Pos::new(3, 2, 6), Pos::new(1, 2, 4), Pos::new(2, 2, 7)] {
            sim.world.submit(Command::Designate {
                area: Area::single(at),
                order: sim::DigOrder::new(sim::DigKind::Floor),
            });
        }
        sim.world.apply_pending();
        assert_eq!(sim.world.jobs().iter().count(), 3);
        let sx = sim.world.map().size().0;
        let tile = |z, x: i32, y: i32| level_decor(&sim.world, z, true)[(y * sx + x) as usize];
        use render::Ghost;
        assert_eq!(tile(5, 1, 1).ghost, Some(Ghost::Wall));
        assert_eq!(tile(5, 2, 1).ghost, Some(Ghost::Floor));
        assert_eq!(tile(5, 3, 1).ghost, Some(Ghost::Floor));
        assert_eq!(tile(5, 3, 2).ghost, Some(Ghost::Plan));
        assert_eq!(tile(5, 4, 1).ghost, None, "natural rock is not a ghost");
        assert_eq!(tile(4, 1, 1).ghost, None, "only the level above ghosts");
        assert!(tile(5, 3, 2).up && !tile(5, 3, 2).down);
        assert!(tile(5, 1, 2).down && !tile(5, 1, 2).up);
        assert!(tile(5, 2, 2).up, "a plan two levels up is a marker too");
        assert!(!tile(6, 3, 2).up && !tile(6, 3, 2).down);
        assert!(tile(6, 3, 2).mark.is_some());
        assert!(tile(4, 3, 2).up && tile(6, 1, 2).down);
        let own = |z, x: i32, y: i32| level_decor(&sim.world, z, false)[(y * sx + x) as usize];
        assert_eq!(own(5, 1, 1).ghost, Some(Ghost::Wall), "built ghost stays");
        assert_eq!(own(5, 3, 2).ghost, None, "no plan ghost from another level");
        assert!(!own(5, 3, 2).up && !own(5, 1, 2).down && !own(4, 3, 2).up);
        assert!(
            own(6, 3, 2).mark.is_some(),
            "the level's own plans still draw"
        );
        let level = |z| plans_shown(&[Pos::new(0, 0, z)], false).count();
        assert_eq!(level(5), 0);
        assert_eq!(plans_shown(&[Pos::new(0, 0, 5)], true).count(), 1);
    }

    #[test]
    fn a_quicksave_loads_back_the_same_colony() {
        let dir = scratch_dir("quicksave");
        let mut sim = new_sim(3, AREA);
        for _ in 0..200 {
            sim.world.step();
        }
        let saved = (sim.world.tick(), sim.world.state_hash());
        let said = sim.save(&dir, saves::QUICK);
        assert_eq!(said, format!("Saved: {}", saves::QUICK));
        assert!(!said.contains(&*dir.to_string_lossy()), "no path: {said}");
        for _ in 0..50 {
            sim.world.step();
        }
        let mut view = test_view();
        view.z = 999;
        let status = sim.load(&dir, saves::QUICK, &mut view);
        assert!(status.starts_with("Loaded"), "{status}");
        assert_eq!((sim.world.tick(), sim.world.state_hash()), saved);
        assert_eq!(sim.era, 1, "the map is redrawn even if versions match");
        assert!(view.z < sim.world.map().size().2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_load_leaves_the_running_colony_alone() {
        let dir = scratch_dir("noload");
        let mut sim = new_sim(3, AREA);
        sim.world.step();
        let before = sim.world.state_hash();
        let mut view = test_view();
        assert!(
            sim.load(&dir, saves::QUICK, &mut view)
                .starts_with("Could not load")
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(saves::path(&dir, saves::QUICK), b"not a save").unwrap();
        let status = sim.load(&dir, saves::QUICK, &mut view);
        assert!(status.contains("not a Ring Legends save"), "{status}");
        assert_eq!(sim.world.state_hash(), before);
        assert_eq!(sim.era, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reclaiming_is_offered_only_once_the_colony_is_lost() {
        let mut world = World::new(Map::layered(1, 1, 2, SURFACE, &mut Rng::new(1)));
        world.set_migration(false);
        world.submit(Command::SpawnCitizen {
            at: Pos::new(8, 8, SURFACE),
        });
        world.apply_pending();
        let view = test_view();
        assert_eq!(view.world_command(Action::Reclaim, &world), None);
        let limit = u64::from(sim::NEEDS[sim::Need::Thirst as usize].limit);
        for _ in 0..limit + 50 {
            world.step();
        }
        assert!(world.lost());
        let Some(Command::SendSettlers { count, provisions }) =
            view.world_command(Action::Reclaim, &world)
        else {
            panic!("no reclaim offered");
        };
        assert_eq!(i32::from(count), START_CITIZENS);
        assert!(provisions.contains(&(material::DRINK, START_SUPPLIES)));
    }

    #[test]
    fn an_alert_click_shows_its_level_and_centres_on_it() {
        let mut view = test_view();
        let at = Pos::new(3, 4, 7);
        view.act(Action::Goto(at));
        assert_eq!(view.z, 7);
        assert_eq!(view.look_at, Some(at));
    }

    fn light_fire(sim: &mut Sim) -> Pos {
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        sim.world.submit(Command::LightFire {
            area: Area::single(at),
            on: true,
        });
        at
    }

    #[test]
    fn urgent_news_pauses_the_game_only_when_set_to() {
        for on in [true, false] {
            let mut sim = history_sim();
            let mut view = test_view();
            assert!(!sim.watch.settings().pauses(alerts::Kind::FireStarted));
            if on {
                dispatch(
                    &mut view,
                    &mut sim,
                    Action::AlertPause(alerts::Kind::FireStarted),
                );
            }
            light_fire(&mut sim);
            sim.world.apply_pending();
            advance(&mut sim, &mut view);
            assert_eq!(sim.paused, on, "fire with pause {on}");
            assert_eq!(
                view.status.as_deref() == Some("Paused: Fire started"),
                on,
                "{:?}",
                view.status
            );
        }
        let mut sim = history_sim();
        let mut view = test_view();
        assert!(sim.watch.settings().pauses(alerts::Kind::RaidSeen));
        dispatch(
            &mut view,
            &mut sim,
            Action::AlertPause(alerts::Kind::RaidSeen),
        );
        assert!(!sim.watch.settings().pauses(alerts::Kind::RaidSeen));
    }

    #[test]
    fn the_news_panel_is_reachable_by_clicking_and_its_toggles_work() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::News))
        );
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F10, Action::Panel(Panel::News)))
        );
        let mut sim = history_sim();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::News));
        assert_eq!(view.panel, Some(Panel::News));
        let rows = side_rows(&sim, &view);
        assert_eq!(rows[0][0].1, "News (F10)");
        assert_eq!(rows.last().unwrap()[0].1, "No news");
        assert_eq!(
            rows[1][0],
            (Some(Action::ToggleNewsFilters), "Filters".to_string())
        );
        assert!(!rows.iter().any(|r| r[0].1.starts_with("Fire started")));
        dispatch(&mut view, &mut sim, Action::ToggleNewsFilters);
        let dir = std::env::temp_dir().join(format!("rl-news-{}", std::process::id()));
        sim.dir = Some(dir.clone());
        for kind in alerts::Kind::ALL {
            let row = side_rows(&sim, &view)
                .into_iter()
                .find(|r| r[0].1.starts_with(kind.label()))
                .unwrap_or_else(|| panic!("no row for {kind:?}"));
            assert_eq!(row.len(), if kind.can_pause() { 2 } else { 1 });
            let before = sim.watch.settings().clone();
            dispatch(&mut view, &mut sim, row[0].0.expect("filter is a button"));
            assert_ne!(sim.watch.settings().shows(kind), before.shows(kind));
            if kind.can_pause() {
                let click = row[1].0.expect("pause is a button");
                dispatch(&mut view, &mut sim, click);
                assert_ne!(sim.watch.settings().pauses(kind), before.pauses(kind));
            }
        }
        assert_eq!(alerts::Settings::load(&dir), sim.watch.settings().clone());
        let kept = sim.watch.settings().clone();
        let name = saves::named(&sim.colony, saves::QUICK);
        saves::write(&dir, &name, &sim.world).unwrap();
        assert!(sim.load(&dir, &name, &mut view).starts_with("Loaded"));
        assert_eq!(sim.watch.settings(), &kept, "loading keeps the settings");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_game_autosaves_every_5000_ticks_not_every_season() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        let dir = scratch_dir("autosave");
        sim.dir = Some(dir.clone());
        for due in [5_000, 10_000] {
            while sim.world.tick() < due - 1 {
                systems::advance(&mut sim, &mut view);
            }
            assert!(!dir.exists(), "no save before tick {due}");
            systems::advance(&mut sim, &mut view);
            assert!(dir.exists(), "a save at tick {due}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn a_great_monster_coming_pauses_and_opens_its_page_even_with_pausing_off() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(5, 5, SURFACE);
        sim.world.put_beast_for_tests(at);
        sim.paused = false;
        assert!(!sim.watch.settings().pauses(alerts::Kind::BeastComes));
        sim.watch.note(&sim.world, &[Event::BeastComes { at }]);
        systems::pause_for_news(&mut sim, &mut view);
        assert!(sim.paused, "the game stops");
        assert_eq!(view.status.as_deref(), Some("Paused: Beast comes"));
        let Some(hud::SitePage::Beast(great, _)) = view.site_page else {
            panic!("its page opens");
        };
        assert!(matches!(great, beastlore::Great::Lore(_)));
        let lines = pages::site_page_lines(&sim.world, &view, view.site_page.unwrap());
        assert!(
            lines[0].1.contains("Test"),
            "titled by its name: {:?}",
            lines[0]
        );
        assert!(lines.len() >= 4, "a full description, not a line");
        view.drop_stale_page(&sim.world);
        assert!(
            view.site_page.is_some(),
            "it stays until the player closes it"
        );
        sim.paused = false;
        systems::pause_for_news(&mut sim, &mut view);
        assert!(!sim.paused, "it asks only once");
    }

    #[test]
    fn clicking_a_great_monster_reaches_its_page_again() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(5, 5, SURFACE);
        let id = sim.world.put_beast_for_tests(at);
        view.hover = Some(at);
        let _ = view.click_site(&sim.world);
        assert_eq!(
            view.site_page,
            Some(hud::SitePage::Beast(beastlore::Great::Monster(id), None))
        );
        let lines = pages::site_page_lines(&sim.world, &view, view.site_page.unwrap());
        assert!(lines.len() >= 4);
    }

    #[test]
    fn a_machines_menu_assigns_releases_and_sets_guards_by_mouse() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let (at, other) = (Pos::new(5, 5, SURFACE), Pos::new(12, 5, SURFACE));
        sim.world.put_engine_for_tests(at, sim::Furniture::Ballista);
        sim.world
            .put_engine_for_tests(other, sim::Furniture::Catapult);
        view.site_page = Some(hud::SitePage::Engine(at));
        let lines = |sim: &Sim, view: &View| {
            pages::site_page_lines(&sim.world, view, view.site_page.unwrap())
        };
        let click = |sim: &mut Sim, view: &mut View, starts: &str| {
            let found = lines(sim, view)
                .into_iter()
                .find(|l| l.1.starts_with(starts) && l.0.is_some());
            let action = found.unwrap_or_else(|| panic!("no {starts}")).0.unwrap();
            dispatch(view, sim, action);
            sim.world.apply_pending();
        };
        let show = |title: &str, sim: &Sim, view: &View| {
            eprintln!("== {title}");
            for l in lines(sim, view) {
                eprintln!("{}{}", l.1, if l.0.is_some() { "  [button]" } else { "" });
            }
        };
        let has = |sim: &Sim, view: &View, text: &str| lines(sim, view).iter().any(|l| l.1 == text);
        show("nobody", &sim, &view);
        assert!(has(&sim, &view, "Shooter: nobody"));
        assert!(has(&sim, &view, "Loader: nobody"));
        assert!(has(&sim, &view, "Guards: off"));
        assert!(!has(&sim, &view, "Release"), "nobody to release");

        click(&mut sim, &mut view, "Shooter:");
        assert!(has(&sim, &view, "Shooter:"), "the list is open");
        show("list", &sim, &view);
        click(&mut sim, &mut view, "Shooter:");
        assert!(!has(&sim, &view, "Shooter:"), "and closes again");
        click(&mut sim, &mut view, "Shooter:");
        let pick = |sim: &Sim, view: &View, n: usize| {
            lines(sim, view)
                .into_iter()
                .filter(|l| l.1.contains(" - fighting "))
                .nth(n)
                .unwrap()
                .1
        };
        let first = pick(&sim, &view, 0);
        click(&mut sim, &mut view, &first);
        click(&mut sim, &mut view, "Loader:");
        let second = pick(&sim, &view, 1);
        click(&mut sim, &mut view, &second);
        let held: Vec<_> = sim.world.posting(at).unwrap().people().collect();
        assert_eq!(held.len(), 2);
        assert_ne!(held[0], held[1]);
        show("both", &sim, &view);

        click(&mut sim, &mut view, "Release");
        assert!(sim.world.posting(at).unwrap().released);
        show("released", &sim, &view);
        click(&mut sim, &mut view, "Man it");
        assert!(!sim.world.posting(at).unwrap().released);

        click(&mut sim, &mut view, "Loader:");
        click(&mut sim, &mut view, "Nobody");
        assert!(has(&sim, &view, "Loader: nobody"));
        show("one empty", &sim, &view);

        click(&mut sim, &mut view, "Guards:");
        for _ in 0..3 {
            click(&mut sim, &mut view, "Add guard");
            let next = lines(&sim, &view)
                .into_iter()
                .find(|l| l.1.contains(" - fighting ") && !l.1.ends_with("(assigned)"))
                .unwrap()
                .1;
            click(&mut sim, &mut view, &next);
        }
        assert_eq!(sim.world.posting(at).unwrap().people().count(), 4);
        for _ in 0..600 {
            sim.world.step();
        }
        show("guards", &sim, &view);
        assert!(has(&sim, &view, "Guards: on"));

        view.site_page = Some(hud::SitePage::Engine(other));
        show("catapult", &sim, &view);
        assert!(has(&sim, &view, "Operator: nobody"));
        click(&mut sim, &mut view, "Operator:");
        show("catapult list", &sim, &view);
    }

    #[test]
    fn a_news_row_with_a_place_jumps_there_and_one_without_does_nothing() {
        let mut sim = history_sim();
        let mut view = test_view();
        let at = light_fire(&mut sim);
        sim.world.apply_pending();
        advance(&mut sim, &mut view);
        sim.watch.note(
            &sim.world,
            &[Event::RaidSeen {
                party: 0,
                from: 0,
                count: 3,
                days: 1,
            }],
        );
        view.panel = Some(Panel::News);
        let rows = side_rows(&sim, &view);
        let row = |text: &str| {
            rows.iter()
                .map(|r| &r[0])
                .find(|c| c.1.ends_with(text))
                .unwrap_or_else(|| panic!("no {text} row"))
        };
        let fire = row("Fire started");
        assert!(fire.1.contains("Year"), "dated: {}", fire.1);
        assert_eq!(fire.0, Some(Action::Goto(at)));
        assert_eq!(row("day away").0, None);
        view.z = 0;
        dispatch(&mut view, &mut sim, fire.0.unwrap());
        assert_eq!((view.z, view.look_at), (at.z, Some(at)));
        let banner = sim.watch.alerts(&sim.world);
        let loud = banner.iter().find(|a| a.kind == alerts::Kind::FireStarted);
        assert_eq!(loud.map(|a| a.at), Some(Some(at)), "the banner jumps too");
    }

    #[test]
    fn the_news_filters_hide_and_show_log_rows_and_a_long_log_lists_them_all() {
        let mut sim = history_sim();
        let mut view = test_view();
        view.panel = Some(Panel::News);
        let event = Event::FireStarted {
            at: Pos::new(3, 3, SURFACE),
        };
        let burning = vec![event; 150];
        sim.watch.note(&sim.world, &burning);
        let count = |sim: &Sim, view: &View| {
            side_rows(sim, view)
                .iter()
                .filter(|r| r[0].1.ends_with("Fire started"))
                .count()
        };
        assert_eq!(count(&sim, &view), 150);
        dispatch(
            &mut view,
            &mut sim,
            Action::AlertShown(alerts::Kind::FireStarted),
        );
        assert_eq!(count(&sim, &view), 0);
        dispatch(
            &mut view,
            &mut sim,
            Action::AlertShown(alerts::Kind::FireStarted),
        );
        assert_eq!(count(&sim, &view), 150);
    }

    #[test]
    fn esc_steps_back_one_level_at_a_time() {
        let mut view = test_view();
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::Escape, Action::Back))
        );
        let sim = new_sim(1, AREA);
        view.selected = sim.world.citizens().iter().next().map(|(id, _)| id);
        view.act(Action::Tool(Tool::Dig(DigKind::Floor)));
        view.act(Action::Panel(Panel::World));
        view.act(Action::ToggleHelp);
        view.drag_start = Some(Pos::new(1, 1, 0));
        view.act(Action::Back);
        assert_eq!(view.drag_start, None);
        assert!(view.help);
        view.act(Action::Back);
        assert!(!view.help);
        assert_eq!(view.panel, Some(Panel::World));
        view.act(Action::Back);
        assert_eq!(view.panel, None);
        assert!(view.category.is_some());
        view.act(Action::Back);
        assert_eq!(view.category, None);
        assert_eq!(view.tool, Tool::Dig(DigKind::Floor));
        view.act(Action::Back);
        assert_eq!(view.tool, Tool::Select);
        assert!(view.selected.is_some());
        view.act(Action::Back);
        assert_eq!(view.selected, None);
    }

    #[test]
    fn f1_toggles_the_help() {
        let mut view = test_view();
        view.act(Action::ToggleHelp);
        assert!(view.help);
        view.act(Action::ToggleHelp);
        assert!(!view.help);
    }

    pub(crate) fn test_view() -> View {
        View {
            order_kinds: Default::default(),
            help: false,
            look_at: None,
            z: 0,
            tool: Tool::Select,
            hover: None,
            drag_start: None,
            choice: Default::default(),
            stamp_material: None,
            well_up: 0,
            well_down: 0,
            cheats: Default::default(),
            selected: None,
            first_person: None,
            follow: false,
            pointer_on_ui: false,
            priority: Priority::LOWEST,
            select: Select::All,
            blueprint: false,
            brush: false,
            painted: None,
            burrow: None,
            auto_part: None,
            squad: None,
            roles: roles::State::default(),
            mission: missions::Draft::default(),
            post: None,
            crime: None,
            editing: None,
            typed: String::new(),
            keys_taken: false,
            zoom: 1.0,
            zoom_request: None,
            zoom_notches: 0.0,
            feel: feel::Feel::default(),
            binds: KEYS.to_vec(),
            rebinding: None,
            keys_page: false,
            feel_dir: None,
            stamps: stamps::starter(),
            stamp: 0,
            fill: stamps::Fill::default(),
            suggest: suggest::Suggest::default(),
            fix: None,
            fort: Default::default(),
            pending: None,
            fix_row: None,
            status: None,
            undo: undo::Undo::default(),
            site_page: None,
            store_at: None,
            engine_pick: None,
            card_tab: ui::inspector::CardTab::default(),
            shop_tab: ui::inspector::ShopTab::Orders,
            linking: None,
            write_medium: sim::Medium::Scroll,
            choose_workers: false,
            order_metals: Default::default(),
            lever_link: false,
            category: None,
            menu: false,
            more_shops: false,
            build_group: None,
            build_find: String::new(),
            debug: false,
            deep: false,
            iso: false,
            rot: 0,
            seen: None,
            overlay: overlay::Overlay::Off,
            panel: None,
            legends: legends::State::default(),
            needs: None,
            attention_sort: false,
            citizen_filter: String::new(),
            units: units::State::default(),
            news_filters: false,
            help_filter: String::new(),
            world_page: None,
            offer: TreatyKind::Trade,
            envoy: None,
            combat_log_open: false,
            last_tab: Hub::first_tabs(),
        }
    }

    #[test]
    fn priority_button_wraps_and_keys_clamp() {
        let mut view = test_view();
        view.act(Action::PriorityCycle);
        assert_eq!(view.priority, Priority::HIGHEST);
        view.act(Action::PriorityDown);
        assert_eq!(view.priority, Priority::HIGHEST);
        view.act(Action::CycleSelect);
        view.act(Action::ToggleBlueprint);
        let order = view.order(DigKind::Floor);
        assert_eq!(order.select, Select::Ore);
        assert!(order.blueprint);
        assert_eq!(order.priority, Priority::HIGHEST);
    }

    #[test]
    fn housing_cycles_its_presets_and_j_gives_the_hovered_bedroom() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        for expect in [1, 2, 3, 0] {
            let command = view
                .world_command(Action::CycleHousing, &sim.world)
                .unwrap();
            sim.world.submit(command);
            sim.world.apply_pending();
            assert_eq!(housing_index(sim.world.housing()), expect);
        }
        let (sx, sy, _) = sim.world.map().size();
        let at = Pos::new(sx / 2, sy / 2 + 3, SURFACE);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        assert_eq!(view.world_command(Action::AssignRoom, &sim.world), None);
        view.hover = Some(at);
        let zone = sim.world.zone_at(at).unwrap().0;
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(id);
        assert_eq!(
            view.world_command(Action::AssignRoom, &sim.world),
            Some(Command::AssignBedroom {
                zone,
                citizen: Some(id)
            })
        );
    }

    #[test]
    fn a_labor_on_the_card_steps_through_off_and_the_seven_priorities() {
        let mut sim = new_sim(1, AREA);
        let id = sim.world.citizens().iter().next().unwrap().0;
        let labor = Labors::HUNTING;
        let level = |sim: &Sim| {
            let c = sim.world.citizens().get(id).unwrap();
            c.labors.contains(labor).then(|| c.priority(labor).level())
        };
        let mut seen = vec![level(&sim)];
        for _ in 0..8 {
            let command = work_cell_command(&sim.world, id, labor).unwrap();
            sim.world.submit(command);
            sim.world.apply_pending();
            seen.push(level(&sim));
        }
        let mut want = vec![None];
        want.extend((1..=7).map(Some));
        want.push(None);
        assert_eq!(seen, want, "off, 1 to 7, off");
        let lower = work_cell_lower_command(&sim.world, id, labor).unwrap();
        sim.world.submit(lower);
        sim.world.apply_pending();
        assert_eq!(level(&sim), Some(7), "right click on off goes to 7");
    }

    #[test]
    fn a_priority_set_by_hand_stays_when_the_citizens_role_is_applied() {
        let mut sim = new_sim(1, AREA);
        let id = sim.world.citizens().iter().next().unwrap().0;
        let role = *sim.world.roles().keys().next().expect("starter roles");
        sim.world.submit(Command::AddCitizenRole {
            citizens: vec![id],
            role,
        });
        sim.world.apply_pending();
        sim.world.submit(Command::SetLaborPriority {
            citizen: id,
            labor: Labors::HAULING,
            priority: Priority::new(2),
        });
        sim.world.apply_pending();
        for _ in 0..50 {
            sim.world.step();
        }
        let c = sim.world.citizens().get(id).unwrap();
        assert!(c.labors.contains(Labors::HAULING));
        assert_eq!(c.priority(Labors::HAULING).level(), 2);
    }

    #[test]
    fn embark_brings_every_species_onto_the_surface() {
        let sim = new_sim(1, AREA);
        let animals = sim.world.animals();
        assert_eq!(animals.len(), START_ANIMALS);
        assert!(animals.iter().all(|(_, a)| a.pos.z == SURFACE));
        for species in Species::ALL {
            assert!(animals.iter().any(|(_, a)| a.species == species));
        }
    }

    #[test]
    fn stockpile_tools_set_and_clear() {
        let mut view = test_view();
        let area = Area::single(Pos::new(1, 1, SURFACE));
        view.act(Action::Tool(Tool::Stockpile(true)));
        assert_eq!(
            view.command(area),
            Some(Command::SetStockpile { area, on: true })
        );
        view.act(Action::Tool(Tool::Stockpile(false)));
        assert_eq!(
            view.command(area),
            Some(Command::SetStockpile { area, on: false })
        );
    }

    #[test]
    fn stamp_tool_places_one_copy_per_tile_of_the_drag() {
        let mut view = test_view();
        view.act(Action::NextStamp);
        assert_eq!(view.tool, Tool::Stamp);
        let (w, _, _) = view.current_stamp().unwrap().size();
        let area = Area::new(Pos::new(0, 0, 9), Pos::new(2 * w - 1, 0, 9));
        let placed = view.stamp_commands(area);
        assert_eq!(placed.len(), 2);
        assert!(matches!(
            placed[1],
            Command::PlaceStamp { at, .. } if at == Pos::new(w, 0, 9)
        ));
        assert_eq!(view.command(area), None);
    }

    #[test]
    fn rotating_changes_the_current_stamp_only() {
        let mut view = test_view();
        let before = view.stamps.clone();
        view.act(Action::RotateStamp);
        assert_eq!(view.stamps[0], before[0].rotated());
        assert_eq!(view.stamps[1..], before[1..]);
        view.act(Action::MirrorStamp);
        assert_eq!(view.stamps[0], before[0].rotated().mirrored());
    }

    #[test]
    fn capturing_nothing_keeps_the_library() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        let n = view.stamps.len();
        view.capture(&sim.world, Area::single(Pos::new(0, 0, 0)));
        assert_eq!(view.stamps.len(), n);
        assert!(view.status.is_some());
    }

    #[test]
    fn the_embark_brings_food_and_drink_that_keeps_everyone_alive() {
        let mut sim = new_sim(1, AREA);
        assert_eq!(sim.world.stock(material::FOOD), u32::from(START_SUPPLIES));
        assert_eq!(sim.world.stock(material::DRINK), u32::from(START_SUPPLIES));
        let limit = u64::from(sim::NEEDS[Need::Thirst as usize].limit);
        for _ in 0..limit + 100 {
            sim.world.step();
        }
        assert_eq!(sim.world.citizens().len(), START_CITIZENS as usize);
        assert!(sim.world.stock(material::DRINK) < u32::from(START_SUPPLIES));
    }

    #[test]
    fn the_zone_tool_cycles_through_its_kinds() {
        let mut view = test_view();
        let zone = Action::Tool(Tool::Zone(Some(ZoneKind::Bedroom)));
        let area = Area::single(Pos::new(1, 1, SURFACE));
        view.act(zone);
        assert_eq!(
            view.command(area),
            Some(Command::SetZone {
                area,
                zone: Some(ZoneKind::Bedroom)
            })
        );
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Dormitory)));
        assert!(view.active(zone));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Hospital)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Pasture)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Temple)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Tavern)));
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Jail)));
        for kind in [
            ZoneKind::Guildhall,
            ZoneKind::Vault,
            ZoneKind::Tomb,
            ZoneKind::Office,
            ZoneKind::Library,
            ZoneKind::Armory,
            ZoneKind::Barracks,
            ZoneKind::ArcheryRange,
            ZoneKind::Warehouse,
            ZoneKind::ThroneRoom,
            ZoneKind::BurialPit,
        ] {
            view.act(zone);
            assert_eq!(view.tool, Tool::Zone(Some(kind)));
        }
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(None));
        assert!(!view.tool.paints());
        view.act(zone);
        assert_eq!(view.tool, Tool::Zone(Some(ZoneKind::Bedroom)));
    }

    #[test]
    fn the_build_tool_cycles_through_beds_workshops_and_walls() {
        let mut view = test_view();
        let tool = Action::Tool(Tool::Build(BED));
        let area = Area::single(Pos::new(1, 1, SURFACE));
        view.act(tool);
        assert_eq!(
            view.command(area),
            Some(Command::PlanFurniture {
                area,
                furniture: Furniture::Bed
            })
        );
        view.act(tool);
        let shop = Furniture::Workshop(WorkshopKind::Stonecutter);
        assert_eq!(view.tool, Tool::Build(Piece::Furniture(shop)));
        assert!(view.active(tool));
        let mut presses = 0;
        while view.tool != Tool::Build(Piece::Wall) {
            view.act(tool);
            presses += 1;
            assert!(presses < PIECES.len(), "the cycle never reaches the wall");
        }
        assert_eq!(
            view.command(area),
            Some(Command::PlanWall {
                area,
                material: None
            })
        );
        for kind in [
            MechKind::Lever,
            MechKind::Bridge,
            MechKind::Trap,
            MechKind::CageTrap,
            MechKind::StoneFallTrap,
            MechKind::WeaponTrap,
            MechKind::Piston,
            MechKind::PlumbPipe,
            MechKind::Floodgate,
            MechKind::Grate,
            MechKind::Door,
            MechKind::Hatch,
            MechKind::PressurePlate,
            MechKind::StockpileSensor,
            MechKind::EnemySensor,
            MechKind::WaterSensor,
        ] {
            view.act(tool);
            assert_eq!(
                view.command(area),
                Some(Command::PlanMechanism { area, kind })
            );
        }
        view.act(tool);
        assert_eq!(
            view.command(area),
            Some(Command::PlanFloor {
                area,
                material: None
            })
        );
        view.act(tool);
        assert_eq!(view.command(area), Some(Command::PlanStairwell { area }));
        view.act(tool);
        assert_eq!(view.command(area), Some(Command::PlanRamp { area }));
        view.act(tool);
        assert_eq!(view.tool, Tool::Build(BED));
        assert_eq!(
            cost_text(Piece::Furniture(shop)),
            "2 stone or ore + 1 any metal"
        );
        assert_eq!(
            cost_text(Piece::Furniture(Furniture::Table)),
            "1 table of any material"
        );
    }

    #[test]
    fn order_keys_change_the_workshop_under_the_pointer() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        assert_eq!(view.world_command(Action::MoreOrders, &sim.world), None);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Smelter),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(view.world_command(Action::FewerOrders, &sim.world), None);
        let more = view.world_command(Action::MoreOrders, &sim.world).unwrap();
        assert_eq!(
            more,
            Command::QueueAdd {
                at,
                recipe: 0,
                count: 1
            }
        );
        sim.world.submit(more);
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&at].orders, 1);
        let again = view.world_command(Action::MoreOrders, &sim.world).unwrap();
        assert_eq!(
            again,
            Command::QueueSetCount {
                at,
                index: 0,
                count: 2
            }
        );
        sim.world.submit(again);
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&at].queue[0].count, 2);
        for want in [1, 0] {
            let fewer = view.world_command(Action::FewerOrders, &sim.world).unwrap();
            sim.world.submit(fewer);
            sim.world.apply_pending();
            assert_eq!(
                sim.world.workshops()[&at]
                    .queue
                    .iter()
                    .map(|l| l.count)
                    .sum::<u16>(),
                want
            );
        }
    }

    #[test]
    fn shift_j_toggles_the_selected_citizen_at_the_workshop() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(view.world_command(Action::ToggleAllowed, &sim.world), None);
        let citizen = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(citizen);
        let add = view
            .world_command(Action::ToggleAllowed, &sim.world)
            .unwrap();
        assert_eq!(
            add,
            Command::SetAllowed {
                at,
                citizen,
                allowed: true
            }
        );
        sim.world.submit(add);
        sim.world.apply_pending();
        assert!(sim.world.workshops()[&at].allowed.contains(&citizen));
        assert_eq!(
            view.world_command(Action::ToggleAllowed, &sim.world),
            Some(Command::SetAllowed {
                at,
                citizen,
                allowed: false
            })
        );
    }

    #[test]
    fn shift_brackets_change_the_standing_order() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(
            view.world_command(Action::FewerKept, &sim.world),
            Some(Command::KeepSet {
                at,
                recipe: 0,
                keep: 0
            })
        );
        let more = view.world_command(Action::MoreKept, &sim.world).unwrap();
        assert_eq!(
            more,
            Command::KeepSet {
                at,
                recipe: 0,
                keep: KEEP_STEP
            }
        );
        sim.world.submit(more);
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&at].keep_of(0), KEEP_STEP);
    }

    #[test]
    fn shift_k_picks_a_workshop_then_links_a_stockpile() {
        let mut sim = new_sim(0, AREA);
        let mut view = test_view();
        let at = Pos::new(3, 3, SURFACE);
        let tile = Pos::new(4, 1, SURFACE);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Stonecutter),
        });
        sim.world.submit(Command::SetStockpile {
            area: Area::new(tile, tile.offset(1, 0, 0)),
            on: true,
        });
        sim.world.apply_pending();
        let take = Action::Link(Link::TakeFrom);
        view.hover = Some(tile);
        assert_eq!(view.world_command(take, &sim.world), None);
        view.hover = Some(at);
        assert_eq!(view.world_command(take, &sim.world), None);
        dispatch(&mut view, &mut sim, take);
        assert_eq!(view.site_page, Some(hud::SitePage::Workshop(at)));
        view.hover = Some(tile);
        let link = view.world_command(take, &sim.world).unwrap();
        assert_eq!(
            link,
            Command::LinkStockpile {
                at,
                tile,
                link: Link::TakeFrom,
                on: true
            }
        );
        sim.world.submit(link);
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&at].take_from.len(), 2);
        let Some(Command::LinkStockpile { on, .. }) = view.world_command(take, &sim.world) else {
            panic!("links");
        };
        assert!(!on);
    }

    /// Puts a workshop on the first free tile near the first citizen.
    pub(crate) fn place_shop(sim: &mut Sim, kind: WorkshopKind) -> Pos {
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        for (dx, dy) in (-6..=6).flat_map(|dx| (-6..=6).map(move |dy| (dx, dy))) {
            let at = start.offset(dx, dy, 0);
            let area = Area::single(at.offset(2, 0, 0));
            let magma = |on| Command::Debug(sim::DebugAction::Magma { area, on });
            if kind.needs_magma() {
                sim.world.submit(magma(true));
            }
            sim.world.submit(Command::PlaceFurniture {
                area: Area::single(at),
                furniture: Furniture::Workshop(kind),
            });
            sim.world.apply_pending();
            if sim.world.workshops().contains_key(&at) {
                return at;
            }
            if kind.needs_magma() {
                sim.world.submit(magma(false));
            }
        }
        panic!("no room for a workshop");
    }

    /// A stockpile tile laid a little way from the workshop, on the first
    /// spot that can hold one.
    fn stockpile_beside(sim: &mut Sim, at: Pos) -> Pos {
        for (dx, dy) in [(0, 2), (2, 0), (0, -2), (-2, 0), (2, 2), (-2, -2)] {
            let tile = at.offset(dx, dy, 0);
            sim.world.submit(Command::SetStockpile {
                area: Area::single(tile),
                on: true,
            });
            sim.world.apply_pending();
            if sim.world.stockpile().contains(&tile) {
                return tile;
            }
        }
        panic!("no room for a stockpile");
    }

    /// Opens the workshop's page by clicking it on the map.
    fn open_shop_page(sim: &mut Sim, view: &mut View, at: Pos) {
        view.hover = Some(at);
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Workshop(at)));
        view.hover = None;
    }

    /// Clicks the button whose line starts with `label`, as the side panel
    /// would, then lets the world carry out the order.
    fn click_line(sim: &mut Sim, view: &mut View, label: &str) {
        let action = side_lines(sim, view)
            .into_iter()
            .find(|(a, line)| a.is_some() && line.starts_with(label))
            .unwrap_or_else(|| panic!("no button {label:?}"))
            .0
            .unwrap();
        dispatch(view, sim, action);
        sim.world.apply_pending();
    }

    /// Clicks the first `cell` after the cell `marker` in the row that
    /// starts with `row`.
    fn click_after(sim: &mut Sim, view: &mut View, row: &str, marker: &str, cell: &str) {
        let action = side_rows(sim, view)
            .into_iter()
            .find(|r| r[0].1.starts_with(row))
            .and_then(|r| {
                let at = r.iter().position(|c| c.1 == marker)?;
                r.into_iter().skip(at).find(|c| c.1 == cell)
            })
            .unwrap_or_else(|| panic!("no cell {cell:?} after {marker:?} in row {row:?}"))
            .0
            .unwrap();
        dispatch(view, sim, action);
        sim.world.apply_pending();
    }

    fn place_mech(sim: &mut Sim, kind: MechKind, skip: &[Pos]) -> Pos {
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        for (dx, dy) in (-8..=8).flat_map(|dx| (-8..=8).map(move |dy| (dx, dy))) {
            let at = start.offset(dx, dy, 0);
            if skip.contains(&at) {
                continue;
            }
            sim.world.submit(Command::PlaceMechanism {
                area: Area::single(at),
                kind,
            });
            sim.world.apply_pending();
            if sim.world.mechanisms().contains_key(&at) {
                return at;
            }
        }
        panic!("no room for a mechanism");
    }

    #[test]
    fn a_lever_is_built_linked_and_pulled_by_clicking() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        let trap = place_mech(&mut sim, MechKind::Trap, &[lever]);
        view.hover = Some(lever);
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Lever(lever)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Lever");
        assert_eq!(lines.last().unwrap().1, "Back");
        click_line(&mut sim, &mut view, "Link to...");
        assert!(view.lever_link);
        view.hover = Some(lever);
        assert_eq!(view.click_site(&sim.world), None, "a lever drives no lever");
        view.hover = Some(trap);
        let command = view.click_site(&sim.world).expect("links");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(view.lever_link, "stays armed for more links");
        click_line(&mut sim, &mut view, "Unlink spike trap");
        assert!(!lever_links(&sim, lever).contains(&trap));
        view.act(Action::Back);
        assert!(!view.lever_link && view.site_page.is_some());
        view.hover = Some(trap);
        click_line(&mut sim, &mut view, "Link to...");
        let command = view.click_site(&sim.world).expect("links");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(lever_links(&sim, lever).contains(&trap));
        click_line(&mut sim, &mut view, "Pull lever");
        assert!(matches!(
            sim.world.mechanisms().get(&lever),
            Some(Mech::Lever(l)) if l.queued
        ));
    }

    /// Like `place_mech`, over a wider square, for pages that need many.
    pub(crate) fn place_mech_wide(sim: &mut Sim, kind: MechKind, skip: &[Pos]) -> Pos {
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        for (dx, dy) in (-30..=30).flat_map(|dx| (-30..=30).map(move |dy| (dx, dy))) {
            let at = start.offset(dx, dy, 0);
            if skip.contains(&at) {
                continue;
            }
            sim.world.submit(Command::PlaceMechanism {
                area: Area::single(at),
                kind,
            });
            sim.world.apply_pending();
            if sim.world.mechanisms().contains_key(&at) {
                return at;
            }
        }
        panic!("no room for a {kind:?}");
    }

    const M8_PIECES: [Piece; 29] = [
        Piece::Furniture(Furniture::Axle),
        Piece::Furniture(Furniture::Gear),
        Piece::Furniture(Furniture::WaterWheel),
        Piece::Furniture(Furniture::Windmill),
        Piece::Furniture(Furniture::Treadmill),
        Piece::Furniture(Furniture::Motor),
        Piece::Furniture(Furniture::Pump),
        Piece::Furniture(Furniture::ScrewPump),
        Piece::Furniture(Furniture::Cistern),
        Piece::Furniture(Furniture::Bellows),
        Piece::Furniture(Furniture::Belt(0)),
        Piece::Furniture(Furniture::Chute),
        Piece::Furniture(Furniture::Lift),
        Piece::Furniture(Furniture::Track),
        Piece::Furniture(Furniture::MotorTrack),
        Piece::Furniture(Furniture::TrackStop),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Millstone)),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Quern)),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::Saw)),
        Piece::Furniture(Furniture::Workshop(WorkshopKind::TripHammer)),
        Piece::Mechanism(MechKind::CageTrap),
        Piece::Mechanism(MechKind::StoneFallTrap),
        Piece::Mechanism(MechKind::WeaponTrap),
        Piece::Mechanism(MechKind::Floodgate),
        Piece::Mechanism(MechKind::Grate),
        Piece::Mechanism(MechKind::Door),
        Piece::Mechanism(MechKind::Hatch),
        Piece::Mechanism(MechKind::PlumbPipe),
        Piece::Mechanism(MechKind::Trap),
    ];

    #[test]
    fn every_m8_piece_is_in_the_tray_and_is_picked_and_planned_by_clicking() {
        let sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        for piece in M8_PIECES {
            let tool = Tool::Build(piece);
            assert!(PIECES.contains(&piece), "{piece:?} in PIECES");
            assert!(in_category(Category::Build, tool), "{piece:?} in the tray");
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert!(tool.name().starts_with("Build: "), "{piece:?} named");
            let planned = match piece {
                Piece::Furniture(furniture) => Command::PlanFurniture { area, furniture },
                Piece::Mechanism(kind) => Command::PlanMechanism { area, kind },
                _ => unreachable!(),
            };
            assert_eq!(view.command(area), Some(planned), "{piece:?} plans");
            assert!(!cost_text(piece).is_empty());
        }
    }

    #[test]
    fn the_grate_is_in_the_build_menu_and_its_page_has_nothing_to_toggle() {
        let grate = Piece::Mechanism(MechKind::Grate);
        let tool = Tool::Build(grate);
        assert!(PIECES.contains(&grate));
        assert!(in_category(Category::Build, tool));
        assert_eq!(tool.name(), "Build: grate");
        assert!(!cost_text(grate).is_empty());
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_mech_wide(&mut sim, MechKind::Grate, &[]);
        assert!(sim.world.barred(at));
        view.hover = Some(at);
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Gate(at)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Grate");
        assert!(
            lines
                .iter()
                .all(|(_, text)| !text.starts_with("Open") && !text.starts_with("Shut")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_workshop_that_will_not_fit_says_why_and_one_that_fits_is_planned() {
        let mut sim = world_sim();
        let kind = WorkshopKind::Carpenter;
        let trees: Vec<Pos> = sim.world.trees().keys().copied().collect();
        let over_tree = trees
            .iter()
            .map(|t| t.offset(1, 0, 0))
            .find(|&p| sim.world.bench_misfit(p, kind).is_none())
            .expect("a tree alone in the way of a bench");
        let mut view = test_view();
        view.z = over_tree.z;
        view.act(Action::Pick(Tool::Build(Piece::Furniture(
            Furniture::Workshop(kind),
        ))));
        let refused = Pos::new(0, 0, view.z);
        view.hover = Some(refused);
        let why = ui::map::hover_lines(&sim, &view).pop().expect("a line");
        assert!(why.warn, "{why:?}");
        assert!(why.text.starts_with("Workshop cannot go here: "), "{why:?}");
        sim.world
            .submit(view.command(Area::single(refused)).unwrap());
        sim.world.apply_pending();
        assert!(sim.world.sites().get(&refused).is_none());
        assert!(hud::place_reason(&sim.world, &view, over_tree).is_none());
        sim.world
            .submit(view.command(Area::single(over_tree)).unwrap());
        sim.world.apply_pending();
        assert!(sim.world.planned_sites().contains_key(&over_tree));
        assert!(!sim.world.waiting_on_trees().is_empty());
        let open = sim
            .world
            .citizens()
            .iter()
            .map(|(_, c)| c.pos)
            .flat_map(|c| (-6..=6).flat_map(move |d| (-6..=6).map(move |e| c.offset(d, e, 0))))
            .find(|&p| {
                let clear = trees
                    .iter()
                    .all(|t| t.z != p.z || (t.x - p.x).abs().max((t.y - p.y).abs()) > 2);
                clear && sim.world.bench_misfit(p, kind).is_none()
            })
            .expect("an open spot near the founders");
        view.hover = Some(open);
        assert!(hud::place_reason(&sim.world, &view, open).is_none());
        sim.world.submit(view.command(Area::single(open)).unwrap());
        sim.world.apply_pending();
        assert!(sim.world.sites().contains_key(&open), "the site is planned");
    }

    #[test]
    fn a_wall_over_a_tree_shows_as_planned_and_undo_takes_the_mark_off() {
        let mut sim = world_sim();
        let p = *sim
            .world
            .trees()
            .keys()
            .find(|&&p| {
                let tile = sim.world.map().get(p).expect("on the map");
                tile.revealed() && tile.shape() == Shape::Floor
            })
            .expect("the start has trees on open ground");
        let marked = |sim: &Sim| sim.world.tree_parts().any(|(q, _, m)| q == p && m);
        let tile = |sim: &Sim| {
            let sx = sim.world.map().size().0;
            systems::level_decor(&sim.world, p.z, false)[(p.y * sx + p.x) as usize]
        };
        assert_eq!(tile(&sim).site, None);
        let mut undo = undo::Undo::default();
        let command = Command::PlanWall {
            area: Area::single(p),
            material: None,
        };
        undo.submit(&mut sim.world, 0, command, false);
        assert!(marked(&sim) && sim.world.planned_sites().contains_key(&p));
        assert_eq!(tile(&sim).site, Some(Piece::Wall));
        undo.undo(&mut sim.world, 0);
        sim.world.apply_pending();
        assert!(!marked(&sim) && sim.world.planned_sites().is_empty());
        assert!(undo.is_empty());
    }

    #[test]
    fn the_cart_and_warehouse_tools_are_picked_by_clicking() {
        let sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        for on in [true, false] {
            let tool = Tool::Cart(on);
            assert!(
                CATEGORIES
                    .iter()
                    .any(|c| c.2.iter().any(|&(t, _)| t == tool))
            );
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(view.command(area), Some(Command::PlaceCart { at, on }));
        }
        let tool = Tool::Zone(Some(ZoneKind::Warehouse));
        assert!(in_category(Category::Zones, tool));
        view.act(Action::Pick(tool));
        assert_eq!(
            view.command(area),
            Some(Command::SetZone {
                area,
                zone: Some(ZoneKind::Warehouse)
            })
        );
    }

    #[test]
    fn the_belt_tool_turns_on_a_rotate_click() {
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(Piece::Furniture(
            Furniture::Belt(0),
        ))));
        assert!(view.tool.is_belt());
        for want in [1, 2, 3, 0] {
            view.act(Action::RotateStamp);
            assert_eq!(
                view.tool,
                Tool::Build(Piece::Furniture(Furniture::Belt(want)))
            );
        }
        assert!(KEYS.iter().any(|k| k.2 == Action::RotateStamp));
    }

    #[test]
    fn a_gate_page_is_reached_by_clicking_and_shuts_and_opens_the_gate() {
        // A hatch only fits a stair tile; it shares the Gate action.
        let mut sim = world_sim();
        let mut view = test_view();
        let mut taken = Vec::new();
        for (kind, name, open_verb, shut_verb) in [
            (
                MechKind::Floodgate,
                "Floodgate",
                "Open floodgate",
                "Shut floodgate",
            ),
            (MechKind::Door, "Door", "Unlock door", "Lock door"),
        ] {
            let at = place_mech_wide(&mut sim, kind, &taken);
            taken.push(at);
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            assert_eq!(view.site_page, Some(hud::SitePage::Gate(at)));
            let shut = |sim: &Sim| {
                sim.world
                    .mechanisms()
                    .get(&at)
                    .and_then(|m| m.gate())
                    .unwrap()
                    .shut
            };
            let before = shut(&sim);
            assert_eq!(side_lines(&sim, &view)[0].1, name);
            let first = if before { open_verb } else { shut_verb };
            click_line(&mut sim, &mut view, first);
            assert_ne!(shut(&sim), before, "{name} flips");
            let second = if before { shut_verb } else { open_verb };
            click_line(&mut sim, &mut view, second);
            assert_eq!(shut(&sim), before, "{name} flips back");
        }
        let pipe = place_mech_wide(&mut sim, MechKind::PlumbPipe, &taken);
        view.hover = Some(pipe);
        view.click_site(&sim.world);
        assert_eq!(view.site_page, Some(hud::SitePage::Gate(pipe)));
        assert_eq!(side_lines(&sim, &view)[0].1, "Pipe");
    }

    #[test]
    fn a_trap_page_toggles_its_reset_and_the_cage_buttons_send_their_commands() {
        let mut sim = world_sim();
        let mut view = test_view();
        let mut taken = Vec::new();
        for kind in [
            MechKind::Trap,
            MechKind::CageTrap,
            MechKind::StoneFallTrap,
            MechKind::WeaponTrap,
        ] {
            let at = place_mech_wide(&mut sim, kind, &taken);
            taken.push(at);
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            assert_eq!(view.site_page, Some(hud::SitePage::Sink(at)), "{kind:?}");
            let by_hand = |sim: &Sim| match sim.world.mechanisms().get(&at) {
                Some(Mech::Trap(t)) => t.by_hand,
                _ => panic!("no trap"),
            };
            let before = by_hand(&sim);
            let label = if before {
                "Reset: by hand"
            } else {
                "Reset: automatic"
            };
            assert!(side_lines(&sim, &view).iter().any(|l| l.1 == label));
            click_line(&mut sim, &mut view, "Reset:");
            assert_ne!(by_hand(&sim), before, "{kind:?} reset flips");
            click_line(&mut sim, &mut view, "Reset:");
            assert_eq!(by_hand(&sim), before);
        }
        let at = taken[1];
        assert_eq!(
            view.world_command(Action::OpenCage(at, true), &sim.world),
            Some(Command::OpenCage { at, tame: true })
        );
        assert_eq!(
            view.world_command(Action::OpenCage(at, false), &sim.world),
            Some(Command::OpenCage { at, tame: false })
        );
        view.act(Action::OpenCage(at, false));
        assert_eq!(view.site_page, Some(hud::SitePage::Sink(at)));
    }

    #[test]
    fn a_warehouse_page_is_reached_by_clicking_and_edits_its_filter_and_priority() {
        let mut sim = world_sim();
        let mut view = test_view();
        let (sx, sy, _) = sim.world.map().size();
        let min = Pos::new(sx / 2 + 6, sy / 2 + 6, SURFACE);
        let area = Area::new(min, min.offset(1, 1, 0));
        view.act(Action::Pick(Tool::Zone(Some(ZoneKind::Warehouse))));
        let command = view.command(area).expect("zone command");
        sim.world.submit(command);
        sim.world.apply_pending();
        let id = sim.world.zone_at(min).expect("a zone").0;
        view.hover = Some(min);
        view.act(Action::Pick(Tool::Select));
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Warehouse(id)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Warehouse");
        assert!(lines.iter().any(|l| l.1 == "Takes: any goods"));
        assert!(
            lines.iter().any(|l| l.1.starts_with("Priority:")),
            "{lines:?}"
        );
        let zone = |sim: &Sim| {
            sim.world
                .zones()
                .get(id)
                .map(|z| (z.filter, z.priority))
                .unwrap()
        };
        click_line(&mut sim, &mut view, "Takes:");
        assert_eq!(zone(&sim).0, Some(sim::WAREHOUSE_FILTERS[0]));
        for _ in 0..sim::WAREHOUSE_FILTERS.len() {
            click_line(&mut sim, &mut view, "Takes:");
        }
        assert_eq!(zone(&sim).0, None, "the filters wrap to any goods");
        let start = zone(&sim).1;
        for step in 1..=sim::WAREHOUSE_TOP + 1 {
            click_line(&mut sim, &mut view, "Priority:");
            assert_eq!(zone(&sim).1, (start + step) % (sim::WAREHOUSE_TOP + 1));
        }
        assert_eq!(zone(&sim).1, start, "the priorities wrap");
    }

    #[test]
    fn a_store_page_is_reached_by_clicking_and_says_how_many_boxes_it_wants() {
        let z = 10;
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, z, &mut Rng::new(1))));
        let mut view = test_view();
        let min = Pos::new(6, 4, z);
        sim.world.submit(Command::SetStockpile {
            area: Area::new(min, min.offset(1, 0, 0)),
            on: true,
        });
        sim.world.apply_pending();
        view.hover = Some(min);
        view.act(Action::Pick(Tool::Select));
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Store(min)));
        let words = |sim: &Sim, view: &View| {
            let lines = side_lines(sim, view);
            lines.into_iter().map(|l| l.1).collect::<Vec<_>>().join("|")
        };
        assert!(
            words(&sim, &view)
                .starts_with("Stockpile|Holds 0 of 80|Boxes: none|-|+|Barrels: none|-|+"),
            "{}",
            words(&sim, &view)
        );
        let mut press = |sim: &mut Sim, bin, more| {
            let action = Action::Store(min, bin, more);
            view.act(action);
            if let Some(command) = view.world_command(action, &sim.world) {
                sim.world.submit(command);
                sim.world.apply_pending();
            }
            words(sim, &view)
        };
        use sim::StoreBin::{Barrel, Box};
        assert!(press(&mut sim, Box, false).contains("|Boxes: none|"));
        assert!(press(&mut sim, Box, true).contains("|Boxes: 1, 0 there|"));
        assert!(press(&mut sim, Barrel, true).contains("|Barrels: 1, 0 there|"));
        let full = press(&mut sim, Barrel, true);
        assert!(full.contains("|Barrels: 1, 0 there|"), "{full}");
        assert!(press(&mut sim, Box, false).contains("|Boxes: none|"));
    }

    #[test]
    fn a_room_page_shows_the_boxes_of_the_store_clicked_in_it() {
        let z = 10;
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, z, &mut Rng::new(1))));
        let mut view = test_view();
        let min = Pos::new(4, 4, z);
        // A bare first tile, then two stores that do not touch.
        let (near, far) = (min.offset(2, 0, 0), min.offset(5, 0, 0));
        let click = |sim: &Sim, view: &mut View, at| {
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            let lines = side_lines(sim, view);
            lines.into_iter().map(|l| l.1).collect::<Vec<_>>().join("|")
        };
        view.act(Action::Pick(Tool::Select));
        for kind in [
            ZoneKind::Vault,
            ZoneKind::Library,
            ZoneKind::Bedroom,
            ZoneKind::Warehouse,
        ] {
            for command in [
                Command::SetZone {
                    area: Area::new(min, min.offset(5, 1, 0)),
                    zone: Some(kind),
                },
                Command::SetStockpile {
                    area: Area::new(min, min.offset(5, 1, 0)),
                    on: false,
                },
            ] {
                sim.world.submit(command);
                sim.world.apply_pending();
            }
            let bare = click(&sim, &mut view, near);
            let page = view.site_page;
            assert!(page.and_then(hud::SitePage::zone).is_some(), "{kind:?}");
            assert!(!bare.contains("Boxes"), "{kind:?}: {bare}");
            for at in [near, far] {
                sim.world.submit(Command::SetStockpile {
                    area: Area::single(at),
                    on: true,
                });
            }
            sim.world.apply_pending();
            let own = bare.strip_suffix("|Back").unwrap();
            let title = own.split('|').next().unwrap();
            let words = click(&sim, &mut view, far);
            assert_eq!(view.site_page, page, "{kind:?}");
            assert!(words.starts_with(title), "{kind:?}: {words}");
            assert!(
                words.ends_with("|Boxes: none|-|+|Barrels: none|-|+|Back"),
                "{kind:?}: {words}"
            );
            if kind != ZoneKind::Warehouse {
                assert!(words.starts_with(own), "{kind:?}: {words}");
            }
            let more = Action::Store(far, sim::StoreBin::Box, true);
            assert!(side_lines(&sim, &view).iter().any(|l| l.0 == Some(more)));
            view.act(more);
            let command = view.world_command(more, &sim.world).unwrap();
            sim.world.submit(command);
            sim.world.apply_pending();
            assert_eq!(view.site_page, page, "{kind:?}: pressing + stays");
            assert_eq!(sim.world.store_wants(far, sim::StoreBin::Box), 1);
            let words = click(&sim, &mut view, far);
            assert!(words.contains("|Boxes: 1, 0 there|"), "{kind:?}: {words}");
            // The other store of a room has its own count.
            if kind != ZoneKind::Warehouse {
                let words = click(&sim, &mut view, near);
                assert!(words.contains("|Boxes: none|"), "{kind:?}: {words}");
            }
        }
    }

    #[test]
    fn a_farm_plot_page_is_reached_by_clicking_and_picks_its_crop() {
        let z = 10;
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, z, &mut Rng::new(1))));
        let mut view = test_view();
        let min = Pos::new(6, 4, z);
        sim.world.submit(Command::SetFarm {
            area: Area::new(min, min.offset(1, 0, 0)),
            on: true,
        });
        sim.world.apply_pending();
        assert_eq!(sim.world.farms().len(), 2);
        view.hover = Some(min);
        view.act(Action::Pick(Tool::Select));
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Farm(min)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Farm plot");
        assert!(lines.iter().any(|l| l.1 == "Plants:"));
        assert!(lines.iter().any(|l| l.1 == "> auto (sunroot)"));
        assert!(
            lines
                .iter()
                .any(|l| l.1 == "Same for the whole field (2 plots)"),
            "{lines:?}"
        );
        let pick = |sim: &Sim| sim.world.farms()[&min].pick;
        let options = sim.world.crops_for(min);
        for kind in &options {
            click_line(&mut sim, &mut view, crop_name(*kind));
            assert_eq!(pick(&sim), Some(*kind));
            let want = format!("> {}", crop_name(*kind));
            let lines = side_lines(&sim, &view);
            assert!(lines.iter().any(|l| l.1 == want), "{lines:?}");
            assert_eq!(lines.iter().filter(|l| l.1.starts_with("> ")).count(), 1);
        }
        click_line(&mut sim, &mut view, "auto (");
        assert_eq!(pick(&sim), None, "auto clears the pick");
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("> auto ("))
        );
        click_line(&mut sim, &mut view, crop_name(options[0]));
        click_line(&mut sim, &mut view, "Same for the whole field");
        let next = min.offset(1, 0, 0);
        assert_eq!(sim.world.farms()[&next].pick, pick(&sim));
        assert_eq!(pick(&sim), Some(options[0]));
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("Waiting: no ")),
            "no seed of the pick waits"
        );
    }

    #[test]
    fn every_crop_and_seed_has_a_name_and_a_colour_and_the_embark_offers_each_seed() {
        let mut names = std::collections::BTreeSet::new();
        for kind in CropKind::ALL {
            assert_eq!(render::material_name(kind.material()), crop_name(kind));
            assert!(names.insert(render::material_name(kind.seed())));
            assert!(names.insert(crop_name(kind)));
            let offered = founding::Supply::ALL
                .iter()
                .any(|s| *s == founding::Supply::Goods(kind.seed()));
            assert!(offered, "{} seed is bought at embark", crop_name(kind));
            assert_eq!(founding::Supply::Goods(kind.seed()).cost(), 2);
        }
    }

    #[test]
    fn power_belt_cart_and_cistern_pages_are_reached_by_clicking_a_piece() {
        let mut sim = world_sim();
        let mut view = test_view();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let mut row = 0;
        for (furniture, title) in [
            (Furniture::Axle, "Axle"),
            (Furniture::Gear, "Gear"),
            (Furniture::WaterWheel, "Water wheel"),
            (Furniture::Windmill, "Windmill"),
            (Furniture::Treadmill, "Treadmill"),
            (Furniture::Motor, "Motor"),
            (Furniture::Pump, "Pump"),
            (Furniture::ScrewPump, "Screw pump"),
            (Furniture::Bellows, "Bellows"),
            (Furniture::Lift, "Lift"),
            (Furniture::MotorTrack, "Motor track"),
            (Furniture::Cistern, "Cistern"),
            (Furniture::Belt(2), "Belt, south"),
            (Furniture::Chute, "Chute"),
            (Furniture::Track, "Track"),
            (Furniture::TrackStop, "Track stop"),
        ] {
            let at = start.offset(-3 + (row % 7), 3 + row / 7, 0);
            row += 1;
            sim.world.submit(Command::PlaceFurniture {
                area: Area::single(at),
                furniture,
            });
            sim.world.apply_pending();
            if sim.world.furniture().get(&at) != Some(&furniture) {
                continue;
            }
            for _ in 0..12 {
                sim.world.step();
            }
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            let Some(hud::SitePage::Power(page)) = view.site_page else {
                panic!("{title}: no power page ({:?})", view.site_page);
            };
            assert_eq!(page, at);
            let lines = side_lines(&sim, &view);
            assert_eq!(lines[0].1, title, "{furniture:?}");
            assert_eq!(lines.last().unwrap().1, "Back");
        }
        assert!(row >= 16);
    }

    #[test]
    fn a_sensor_page_is_reached_by_clicking_and_links_watches_and_sets_its_level() {
        let mut sim = world_sim();
        let mut view = test_view();
        let mut taken = Vec::new();
        for kind in [
            MechKind::StockpileSensor,
            MechKind::EnemySensor,
            MechKind::WaterSensor,
            MechKind::PressurePlate,
        ] {
            let at = place_mech_wide(&mut sim, kind, &taken);
            taken.push(at);
            view.hover = Some(at);
            assert_eq!(view.click_site(&sim.world), None);
            assert_eq!(view.site_page, Some(hud::SitePage::Lever(at)), "{kind:?}");
            assert!(
                side_lines(&sim, &view)
                    .iter()
                    .any(|l| l.1.starts_with("Link to..."))
            );
        }
        let (sensor, door_spot) = (taken[2], place_mech_wide(&mut sim, MechKind::Door, &taken));
        let level = |sim: &Sim| match sim.world.mechanisms().get(&sensor) {
            Some(Mech::Sensor(s)) => s.level,
            _ => panic!("no sensor"),
        };
        view.hover = Some(sensor);
        view.click_site(&sim.world);
        let start = level(&sim);
        click_line(&mut sim, &mut view, "Raise level");
        assert_eq!(level(&sim), start + 1);
        click_line(&mut sim, &mut view, "Lower level");
        click_line(&mut sim, &mut view, "Lower level");
        assert_eq!(level(&sim), start - 1);
        click_line(&mut sim, &mut view, "Link to...");
        view.hover = Some(door_spot);
        let command = view.click_site(&sim.world).expect("links the door");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("Unlink door"))
        );
        click_line(&mut sim, &mut view, "Unlink door");
        assert!(
            !side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("Unlink door"))
        );
        assert!(view.lever_link, "linking stays armed");
        let near = sim.world.citizens().iter().next().unwrap().1.pos;
        view.hover = Some(near);
        let command = view.click_site(&sim.world).expect("a tile to watch");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with("Watching"))
        );
    }

    fn piston_of(sim: &Sim, at: Pos) -> sim::Piston {
        match sim.world.mechanisms().get(&at) {
            Some(Mech::Piston(p)) => *p,
            _ => panic!("no piston"),
        }
    }

    #[test]
    fn a_piston_wall_page_is_reached_by_clicking_and_edits_reach_facing_and_safety() {
        let mut sim = world_sim();
        let mut view = test_view();
        let piston = place_mech(&mut sim, MechKind::Piston, &[]);
        view.hover = Some(piston);
        assert_eq!(view.click_site(&sim.world), None);
        assert_eq!(view.site_page, Some(hud::SitePage::Piston(piston)));
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Piston wall");
        assert_eq!(lines.last().unwrap().1, "Back");
        assert!(piston_of(&sim, piston).safety, "on by default");
        click_line(&mut sim, &mut view, "Safety");
        assert!(!piston_of(&sim, piston).safety);
        click_line(&mut sim, &mut view, "Facing");
        assert_eq!(piston_of(&sim, piston).facing, 1);
        for _ in 0..5 {
            click_line(&mut sim, &mut view, "More reach");
        }
        assert_eq!(piston_of(&sim, piston).reach, sim::PISTON_REACH);
        click_line(&mut sim, &mut view, "Less reach");
        assert_eq!(piston_of(&sim, piston).reach, sim::PISTON_REACH - 1);
        for _ in 0..5 {
            click_line(&mut sim, &mut view, "Less reach");
        }
        assert_eq!(piston_of(&sim, piston).reach, 1);
        view.act(Action::Back);
        assert_eq!(view.site_page, None);
    }

    #[test]
    fn a_lever_links_a_piston_and_says_when_a_citizen_is_in_the_way() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        let piston = place_mech(&mut sim, MechKind::Piston, &[lever]);
        view.site_page = Some(hud::SitePage::Lever(lever));
        click_line(&mut sim, &mut view, "Link to...");
        view.hover = Some(piston);
        let command = view.click_site(&sim.world).expect("links a piston");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert!(lever_links(&sim, lever).contains(&piston));
        let lines = side_lines(&sim, &view);
        assert!(
            lines
                .iter()
                .any(|(_, l)| l.starts_with("Unlink piston wall"))
        );
        assert!(!lines.iter().any(|(_, l)| l == "Citizen in the way"));
    }

    #[test]
    fn the_lever_page_says_citizen_in_the_way_while_the_safety_holds_a_piston() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        let piston = place_mech(&mut sim, MechKind::Piston, &[lever]);
        view.site_page = Some(hud::SitePage::Lever(lever));
        sim.world.submit(Command::LinkLever {
            lever,
            target: piston,
            on: true,
        });
        let Some(Mech::Piston(p)) = sim.world.mechanisms().get(&piston) else {
            panic!("a piston")
        };
        let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1)][usize::from(p.facing)];
        let in_zone = piston.offset(dx, dy, 0);
        sim.world.submit(Command::SpawnCitizen { at: lever });
        sim.world.submit(Command::SpawnCitizen { at: in_zone });
        sim.world.apply_pending();
        let (stuck, _) = sim
            .world
            .citizens()
            .iter()
            .find(|(_, c)| c.pos == in_zone)
            .expect("a citizen spawned in the zone");
        sim.world.submit(Command::SetLabors {
            citizen: stuck,
            labors: sim::Labors::NONE,
        });
        click_line(&mut sim, &mut view, "Pull lever");
        let mut said = false;
        for _ in 0..600 {
            sim.world.step();
            let lines = side_lines(&sim, &view);
            let shown = lines.iter().any(|(_, l)| l == "Citizen in the way");
            assert_eq!(shown, sim.world.piston_blocked(piston));
            said |= shown;
        }
        assert!(said, "the page never said so");
    }

    fn lever_links(sim: &Sim, lever: Pos) -> Vec<Pos> {
        match sim.world.mechanisms().get(&lever) {
            Some(Mech::Lever(l)) => l.links.iter().copied().collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn every_tool_in_the_menus_is_named_and_the_mechanisms_are_buildable() {
        for kind in [
            MechKind::Lever,
            MechKind::Bridge,
            MechKind::Trap,
            MechKind::Piston,
        ] {
            let tool = Tool::Build(Piece::Mechanism(kind));
            assert!(
                CATEGORIES
                    .iter()
                    .any(|(_, _, tools)| tools.iter().any(|&(t, _)| t == tool))
            );
            assert!(tool.name().starts_with("Build: "));
            assert!(PIECES.contains(&Piece::Mechanism(kind)));
        }
        assert_eq!(
            cost_text(Piece::Mechanism(MechKind::Trap)),
            "1 mechanism + 1 any metal"
        );
    }

    #[test]
    fn the_floor_tool_is_a_button_in_build_and_a_drag_plans_floors() {
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        let tool = Tool::Build(Piece::Floor);
        assert!(
            build
                .2
                .iter()
                .any(|&(t, l)| t == tool && l == "Floor or roof")
        );
        let area = Area::new(Pos::new(0, 0, 3), Pos::new(2, 2, 3));
        let mut view = test_view();
        view.act(Action::Pick(tool));
        assert_eq!(view.tool, tool);
        assert!(view.tool.paints());
        assert_eq!(
            view.command(area),
            Some(Command::PlanFloor {
                area,
                material: None
            })
        );
        assert_eq!(cost_text(Piece::Floor), "1 of any material");
    }

    #[test]
    fn a_roofed_sunroot_plot_says_it_is_stalled_and_a_dragged_floor_spans_from_a_wall() {
        let z = 10;
        let mut map = Map::layered(1, 1, 1, z, &mut Rng::new(1));
        map.set(
            Pos::new(5, 4, z),
            sim::Tile::new(material::BLOCK, Shape::Wall).with_revealed(true),
        );
        let mut sim = Sim::running(World::new(map));
        let plot = Pos::new(6, 4, z);
        for command in [
            Command::SpawnCitizen {
                at: Pos::new(2, 2, z),
            },
            Command::SetFarm {
                area: Area::single(plot),
                on: true,
            },
            Command::AddGoods {
                at: Pos::new(3, 2, z),
                material: material::SUNROOT_SEED,
                amount: 2,
            },
            Command::AddGoods {
                at: Pos::new(4, 2, z),
                material: material::BLOCK,
                amount: 6,
            },
            Command::AddGoods {
                at: Pos::new(3, 3, z),
                material: material::FOOD,
                amount: 100,
            },
            Command::AddGoods {
                at: Pos::new(4, 3, z),
                material: material::DRINK,
                amount: 100,
            },
            Command::AddItem {
                at: Pos::new(2, 3, z),
                kind: sim::ItemKind::Stool,
                material: material::WOOD,
            },
        ] {
            sim.world.submit(command);
        }
        sim.world.apply_pending();
        let mut guard = 0;
        while sim.world.farms()[&plot].crop.is_none() {
            sim.world.step();
            guard += 1;
            assert!(guard < 3000, "the crop was never planted");
        }
        let mut view = test_view();
        view.hover = Some(plot);
        assert!(
            hud::info_text(&sim, &view)
                .to_lowercase()
                .contains("sunroot growing")
        );
        view.act(Action::Pick(Tool::Build(Piece::Floor)));
        let area = Area::new(Pos::new(5, 4, z + 1), Pos::new(7, 4, z + 1));
        sim.world
            .submit(view.command(area).expect("the floor tool acts on a drag"));
        sim.world.apply_pending();
        assert_eq!(sim.world.sites().len(), 3);
        while sim.world.map().get(plot.up()).unwrap().shape() != Shape::Floor {
            sim.world.step();
            guard += 1;
            assert!(guard < 6000, "the roof was never built");
        }
        let grown = sim.world.farms()[&plot].crop.expect("kept").growth;
        for _ in 0..3 * sim::GROW_PERIOD {
            sim.world.step();
        }
        assert_eq!(sim.world.farms()[&plot].crop.expect("kept").growth, grown);
        view.tool = Tool::Select;
        let text = hud::info_text(&sim, &view);
        assert!(
            text.to_lowercase().contains("sunroot stalled under a roof"),
            "{text}"
        );
    }

    #[test]
    fn the_stair_and_ramp_buttons_pick_their_tools_and_a_drag_plans_them() {
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        let sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        for (piece, label, plan) in [
            (Piece::Stair, "Stair", Command::PlanStairwell { area }),
            (Piece::Ramp, "Ramp", Command::PlanRamp { area }),
        ] {
            let tool = Tool::Build(piece);
            assert!(build.2.iter().any(|&(t, l)| t == tool && l == label));
            assert!(PIECES.contains(&piece));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(
                tool.name().to_lowercase(),
                if piece == Piece::Stair {
                    "build: stairwell"
                } else {
                    "build: ramp"
                }
            );
            assert_eq!(view.command(area), Some(plan), "a drag with {label}");
            assert_eq!(cost_text(piece), "2 of any material");
        }
    }

    #[test]
    fn the_stairwell_tool_is_the_only_stair_button_and_u_picks_it() {
        let all: Vec<_> = CATEGORIES.iter().flat_map(|c| c.2.iter()).collect();
        assert!(!all.iter().any(|&&(t, _)| t == Tool::Dig(DigKind::Stair)));
        let (_, _, action, _) = KEYS
            .iter()
            .find(|k| k.1 == KeyCode::KeyU)
            .expect("U is bound");
        assert_eq!(*action, Action::Pick(Tool::Build(Piece::Stair)));
    }

    #[test]
    fn the_level_buttons_stretch_a_stairwell_drag_up_and_down() {
        let world = new_sim(1, AREA).world;
        let mut view = test_view();
        let (up, down) = (Action::WellUp, Action::WellDown);
        assert!(!view.shown(&world, up) && !view.shown(&world, down));
        view.act(Action::Pick(Tool::Build(Piece::Stair)));
        assert!(view.shown(&world, up) && view.shown(&world, down));
        let area = Area::new(Pos::new(2, 3, 5), Pos::new(4, 3, 5));
        assert_eq!(view.command(area), Some(Command::PlanStairwell { area }));
        view.act(up);
        view.act(up);
        view.act(down);
        let tall = Area::new(Pos::new(2, 3, 4), Pos::new(4, 3, 7));
        assert_eq!(
            view.command(area),
            Some(Command::PlanStairwell { area: tall })
        );
        for _ in 0..MAX_WELL {
            view.act(up);
        }
        assert_eq!(view.well_up, 1, "the count wraps to none and on");
        view.act(Action::Pick(Tool::Build(Piece::Ramp)));
        assert!(!view.shown(&world, up));
    }

    #[test]
    fn the_swap_button_picks_a_tool_and_a_drag_swaps_stairs_and_ramps() {
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        assert!(build.2.iter().any(|&(t, _)| t == Tool::Convert));
        let area = Area::new(Pos::new(1, 1, 5), Pos::new(2, 2, 5));
        let mut view = test_view();
        view.act(Action::Pick(Tool::Convert));
        assert_eq!(view.command(area), Some(Command::SwapSlopes { area }));
        assert_eq!(view.tool.name(), "Swap stair and ramp");
    }

    #[test]
    fn a_stair_drag_puts_a_stair_site_in_the_world() {
        let mut sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let area = Area::single(at);
        let mut view = test_view();
        view.act(Action::Pick(Tool::Build(Piece::Stair)));
        let command = view.command(area).expect("a stair plan");
        sim.world.submit(command);
        sim.world.apply_pending();
        assert_eq!(
            sim.world.sites().get(&at).map(|s| s.piece),
            Some(Piece::Stair)
        );
    }

    #[test]
    fn the_clean_orders_are_buttons_in_orders_and_a_drag_marks_or_unmarks_blood() {
        let orders = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Orders)
            .expect("orders category");
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(2, 2, 0));
        let mut view = test_view();
        for (on, label) in [(true, "Clean"), (false, "Unmark cleaning")] {
            let tool = Tool::Clean(on);
            assert!(orders.2.iter().any(|&(t, l)| t == tool && l == label));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(tool.name(), label);
            assert_eq!(
                view.command(area),
                Some(Command::MarkGore { area, on }),
                "a drag with {label} sends the order"
            );
        }
    }

    #[test]
    fn the_dig_tray_has_cancel_and_it_clears_mine_and_channel_marks_and_keeps_its_key() {
        let (sx, sy, _) = new_sim(1, AREA).world.map().size();
        let at = Pos::new(sx / 2, sy / 2, SURFACE - 1);
        let area = Area::new(at, at.offset(1, 1, 0));
        for kind in [DigKind::Floor, DigKind::Channel] {
            let mut sim = new_sim(1, AREA);
            sim.world.submit(Command::Designate {
                area,
                order: DigOrder::new(kind),
            });
            sim.world.apply_pending();
            assert!(sim.world.open_jobs() > 0, "{kind:?} was designated");
            let mut view = test_view();
            view.act(Action::Category(Category::Dig));
            let world = &sim.world;
            assert!(view.shown(world, Action::Pick(Tool::Cancel)));
            view.act(Action::Pick(Tool::Cancel));
            assert_eq!(view.category, Some(Category::Dig), "the tray stays");
            let cmd = view.command(area).expect("cancel sends an order");
            sim.world.submit(cmd);
            sim.world.apply_pending();
            assert_eq!(sim.world.open_jobs(), 0, "{kind:?} mark is gone");
        }
        let dig = CATEGORIES.iter().find(|c| c.0 == Category::Dig).unwrap();
        assert!(dig.2.contains(&(Tool::Cancel, "Cancel plans")));
        let mut view = test_view();
        view.act(Action::Category(Category::Orders));
        assert!(view.shown(&new_sim(1, AREA).world, Action::Pick(Tool::Cancel)));
        view.act(Action::Pick(Tool::Cancel));
        assert_eq!(view.category, Some(Category::Orders), "Orders keeps it");
        assert!(
            KEYS.iter()
                .any(|k| k.1 == KeyCode::KeyX && k.2 == Action::Tool(Tool::Cancel))
        );
    }

    #[test]
    fn the_compost_tools_are_buttons_and_drags_send_their_orders() {
        let zones = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Zones)
            .expect("zones category");
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(2, 2, 0));
        let mut view = test_view();
        for on in [true, false] {
            let tool = Tool::Fertilize(on);
            assert!(zones.2.iter().any(|&(t, _)| t == tool));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(view.command(area), Some(Command::SetFertilize { area, on }));
            let tool = Tool::Soil(on);
            assert!(zones.2.iter().any(|&(t, _)| t == tool));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(view.command(area), Some(Command::SpreadSoil { area, on }));
        }
    }

    #[test]
    fn the_compost_bin_is_a_build_button() {
        let tool = Tool::Build(Piece::Furniture(Furniture::CompostBin));
        let build = CATEGORIES
            .iter()
            .find(|c| c.0 == Category::Build)
            .expect("build category");
        assert!(build.2.iter().any(|&(t, _)| t == tool));
        let mut view = test_view();
        view.act(Action::Pick(tool));
        assert_eq!(view.tool, tool);
    }

    #[test]
    fn a_lever_with_nothing_to_pull_still_shows_its_page_and_a_gone_lever_closes_it() {
        let mut sim = world_sim();
        let mut view = test_view();
        let lever = place_mech(&mut sim, MechKind::Lever, &[]);
        view.site_page = Some(hud::SitePage::Lever(lever));
        view.drop_stale_page(&sim.world);
        assert!(view.site_page.is_some());
        let other = lever.offset(1, 0, 0);
        view.site_page = Some(hud::SitePage::Lever(other));
        view.drop_stale_page(&sim.world);
        assert_eq!(view.site_page, None);
    }

    #[test]
    fn clicking_a_workshop_opens_its_page_and_esc_steps_back() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        view.act(Action::Panel(Panel::Citizens));
        open_shop_page(&mut sim, &mut view, at);
        let lines = side_lines(&sim, &view);
        assert_eq!(lines[0].1, "Forge");
        assert_eq!(lines.last().unwrap().1, "Back");
        view.act(Action::Back);
        assert_eq!(view.site_page, None);
        assert_eq!(side_lines(&sim, &view)[0].1, "Citizens (F2)");
        open_shop_page(&mut sim, &mut view, at);
        view.hover = Some(at.offset(0, 0, 0));
        dispatch(&mut view, &mut sim, Action::Back);
        assert_eq!(view.site_page, None);
        open_shop_page(&mut sim, &mut view, at);
        view.hover = Some(Pos::new(0, 0, at.z));
        view.click_site(&sim.world);
        assert_eq!(view.site_page, None, "bare ground closes the page");
    }

    fn drawn_rows(sim: &Sim, view: &View) -> Vec<panels::PanelRow> {
        let site = view.site_page.unwrap();
        pages::drawn_page(&sim.world, view, site).flatten()
    }

    fn has(rows: &[panels::PanelRow], label: &str) -> bool {
        rows.iter().flatten().any(|c| c.1.starts_with(label))
    }

    #[test]
    fn the_workshop_inspector_splits_into_three_tabs() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        let orders = drawn_rows(&sim, &view);
        assert_eq!(orders[0][0].1, "Forge");
        assert_eq!(orders.last().unwrap()[0].1, "Back");
        assert!(has(&orders, "Nothing queued") && has(&orders, "Keep: none"));
        assert!(has(
            &orders,
            &product_text(WorkshopKind::Forge.recipes()[0])
        ));
        assert!(!has(&orders, "Choose workers") && !has(&orders, "Burrow only"));
        view.act(Action::ShopTab(ui::inspector::ShopTab::Workers));
        let workers = drawn_rows(&sim, &view);
        assert!(has(&workers, "Choose workers") && !has(&workers, "Orders "));
        view.act(Action::ShopTab(ui::inspector::ShopTab::Setup));
        let setup = drawn_rows(&sim, &view);
        assert!(has(&setup, "Burrow only") && has(&setup, "Input from"));
        assert!(has(&setup, "Product to") && has(&setup, "Smithing skill"));
        assert!(!has(&setup, "Choose workers"));
    }

    #[test]
    fn every_workshop_tab_cell_has_its_old_action() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        let old: Vec<_> = pages::site_page_rows(&sim.world, &view, view.site_page.unwrap())
            .into_iter()
            .flatten()
            .filter(|c| c.0.is_some())
            .collect();
        let mut drawn = Vec::new();
        for tab in ui::inspector::ShopTab::ALL {
            view.shop_tab = tab;
            drawn.extend(drawn_rows(&sim, &view).into_iter().flatten());
        }
        for cell in old {
            assert!(drawn.contains(&cell), "tabs lost {cell:?}");
        }
    }

    #[test]
    fn the_tab_buttons_are_actions_that_light_the_open_tab() {
        let mut view = test_view();
        assert!(view.shown(
            &world_sim().world,
            Action::ShopTab(ui::inspector::ShopTab::Orders)
        ));
        view.act(Action::CardTab(ui::inspector::CardTab::Work));
        assert_eq!(view.card_tab, ui::inspector::CardTab::Work);
        assert!(view.shown(
            &world_sim().world,
            Action::CardTab(ui::inspector::CardTab::Work)
        ));
    }

    #[test]
    fn a_site_page_opens_in_the_inspector_not_the_hub() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        view.act(Action::Panel(Panel::Citizens));
        open_shop_page(&mut sim, &mut view, at);
        assert_eq!(
            side_page(&sim, &view).title().as_deref(),
            Some("Citizens (F2)")
        );
        assert!(ui::inspector::page(&sim, &view).is_none());
        let (title, body) = ui::float::page(&sim, &view).unwrap();
        assert_eq!(title, "Forge");
        assert!(!body.is_empty());
        assert!(
            !body
                .iter()
                .any(|b| matches!(b, ui::Block::Header(c) if c.label == "Forge")),
            "the title bar says it, not the body"
        );
    }

    #[test]
    fn every_site_page_opens_in_the_window_and_the_citizen_card_stays_in_the_inspector() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        assert!(ui::float::page(&sim, &view).is_none());
        open_shop_page(&mut sim, &mut view, at);
        assert!(ui::float::page(&sim, &view).is_some());
        view.act(Action::Back);
        assert!(ui::float::page(&sim, &view).is_none());
        let id = sim.world.citizens().iter().next().map(|(id, _)| id);
        view.selected = id;
        assert!(ui::inspector::page(&sim, &view).is_some());
        assert!(ui::float::page(&sim, &view).is_none());
        open_shop_page(&mut sim, &mut view, at);
        assert!(ui::inspector::page(&sim, &view).is_some());
        assert!(ui::float::page(&sim, &view).is_some());
    }

    #[test]
    fn the_citizen_inspector_has_six_tabs_with_their_content() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(id);
        let rows = |view: &View| ui::inspector::page(&sim, view).unwrap().flatten();
        let status = rows(&view);
        assert!(status[0].iter().any(|c| c.0 == Some(Action::CloseCard)));
        let strip = status
            .iter()
            .find(|r| matches!(r[0].0, Some(Action::CardTab(_))))
            .expect("a strip");
        let strip: Vec<_> = strip.iter().map(|c| c.1.as_str()).collect();
        assert_eq!(strip, ["Who", "Needs", "Work", "Kin", "Gear", "Life"]);
        view.card_tab = ui::inspector::CardTab::Needs;
        assert!(has(&rows(&view), "Food") || has(&rows(&view), "Hunger"));
        view.card_tab = ui::inspector::CardTab::Work;
        let work = rows(&view);
        assert!(
            work.iter()
                .flatten()
                .any(|c| matches!(c.0, Some(Action::WorkCell(..))))
        );
        view.card_tab = ui::inspector::CardTab::Gear;
        assert!(!rows(&view).is_empty());
        view.selected = None;
        assert!(ui::inspector::page(&sim, &view).is_none());
    }

    #[test]
    fn the_links_of_the_open_workshop_are_drawn_on_the_map() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        view.z = at.z;
        assert!(ui::links::ends(&sim.world, &view).is_empty());
        open_shop_page(&mut sim, &mut view, at);
        assert!(ui::links::ends(&sim.world, &view).is_empty());
        let tile = at.offset(2, 0, 0);
        sim.world.submit(Command::SetStockpile {
            area: Area::single(tile),
            on: true,
        });
        sim.world.apply_pending();
        sim.world.submit(Command::LinkStockpile {
            at,
            tile,
            link: Link::GiveTo,
            on: true,
        });
        sim.world.apply_pending();
        let ends = ui::links::ends(&sim.world, &view);
        assert_eq!(ends.len(), 1);
        assert_eq!((ends[0].0, ends[0].1), (at, tile));
        view.z += 1;
        assert!(ui::links::ends(&sim.world, &view).is_empty());
    }

    /// Clicks the cell of the open workshop page that does `action`.
    fn click_action(sim: &mut Sim, view: &mut View, action: Action) {
        let cell = side_lines(sim, view)
            .into_iter()
            .find(|l| l.0 == Some(action))
            .unwrap_or_else(|| panic!("no cell for {action:?}"));
        dispatch(view, sim, cell.0.unwrap());
        sim.world.apply_pending();
    }

    #[test]
    fn the_workshop_page_lists_queue_and_keep_lines_and_edits_each() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        let shop = |sim: &Sim| sim.world.workshops()[&at].clone();
        let edit = |e: ShopEdit| Action::Shop(at, e);
        let shown = |sim: &Sim, view: &View| -> Vec<String> {
            side_lines(sim, view).into_iter().map(|l| l.1).collect()
        };
        assert!(shown(&sim, &view).contains(&"Nothing queued".to_string()));
        assert!(shown(&sim, &view).contains(&"Keep: none".to_string()));
        click_action(&mut sim, &mut view, edit(ShopEdit::QueueAdd(0)));
        click_action(&mut sim, &mut view, edit(ShopEdit::QueueMore(0)));
        let first = shop(&sim).queue.clone();
        assert_eq!((first[0].recipe, first[0].count), (0, 2));
        click_action(&mut sim, &mut view, edit(ShopEdit::KeepMore(0)));
        click_action(&mut sim, &mut view, edit(ShopEdit::KeepMore(0)));
        assert_eq!(shop(&sim).keep_of(0), 2 * KEEP_STEP);
        click_action(&mut sim, &mut view, edit(ShopEdit::KeepFewer(0)));
        assert_eq!(shop(&sim).keep_of(0), KEEP_STEP);
        click_action(&mut sim, &mut view, edit(ShopEdit::QueueAdd(1)));
        click_action(&mut sim, &mut view, edit(ShopEdit::KeepMore(1)));
        let s = shop(&sim);
        assert_eq!(&s.queue[0], &first[0], "a new line leaves the old one");
        assert_eq!((s.queue[1].recipe, s.queue[1].count), (1, 1));
        assert_eq!((s.keep_of(0), s.keep_of(1)), (KEEP_STEP, KEEP_STEP));
        let lines = shown(&sim, &view);
        assert!(lines.iter().any(|l| l.starts_with("1. ")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("2. ")), "{lines:?}");
        assert_eq!(
            lines.iter().filter(|l| l.contains(": have ")).count(),
            2,
            "{lines:?}"
        );
        click_action(&mut sim, &mut view, edit(ShopEdit::QueueDown(0)));
        let s = shop(&sim);
        assert_eq!((s.queue[0].recipe, s.queue[1].recipe), (1, 0));
        click_action(&mut sim, &mut view, edit(ShopEdit::QueueUp(1)));
        assert_eq!(shop(&sim).queue[0].recipe, 0);
        click_action(&mut sim, &mut view, edit(ShopEdit::QueueRemove(0)));
        let s = shop(&sim);
        assert_eq!((s.queue.len(), s.queue[0].recipe), (1, 1));
        click_action(&mut sim, &mut view, edit(ShopEdit::QueueFewer(0)));
        assert!(shop(&sim).queue.is_empty());
        click_action(&mut sim, &mut view, edit(ShopEdit::KeepFewer(1)));
        let s = shop(&sim);
        assert_eq!(s.keeps.len(), 1);
        assert_eq!(s.keep_of(0), KEEP_STEP);
    }

    #[test]
    fn the_forge_page_lists_each_item_once_and_a_click_picks_its_metal() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        let recipes = WorkshopKind::Forge.recipes();
        let helm = recipes
            .iter()
            .position(|r| r.product == sim::Product::Item(sim::ItemKind::Helm))
            .unwrap();
        let rows = drawn_rows(&sim, &view);
        let helms = |rows: &[panels::PanelRow]| -> Vec<Vec<String>> {
            rows.iter()
                .filter(|r| r[0].1.contains("helm") && r.len() > 1)
                .map(|r| r.iter().map(|c| c.1.clone()).collect())
                .collect()
        };
        let first = helms(&rows);
        assert_eq!(first.len(), 1, "{first:?}");
        assert_eq!(&first[0][1..], ["Keep", "any metal"]);
        assert!(
            first[0][0].starts_with("1 helm, any metal <- "),
            "{first:?}"
        );
        let mut seen = Vec::new();
        for &metal in WorkshopKind::Forge.order_metals() {
            let pick = ShopEdit::Metal(helm as u8, Some(metal));
            click_action(&mut sim, &mut view, Action::Shop(at, pick));
            let now = helms(&drawn_rows(&sim, &view));
            assert_eq!(now.len(), 1, "{now:?}");
            seen.push(now[0][2].clone());
        }
        assert_eq!(seen, ["copper", "tin", "iron", "bronze", "steel"]);
        assert_eq!(drawn_rows(&sim, &view).len(), rows.len(), "no rows added");
        let bronze = WorkshopKind::Forge.in_metal(helm, Some(sim::material::BRONZE_BAR));
        // Steel wraps round to any metal; on from there to bronze.
        use sim::material::{BRONZE_BAR, COPPER_BAR, IRON_BAR, TIN_BAR};
        for next in [
            None,
            Some(COPPER_BAR),
            Some(TIN_BAR),
            Some(IRON_BAR),
            Some(BRONZE_BAR),
        ] {
            let pick = ShopEdit::Metal(helm as u8, next);
            click_action(&mut sim, &mut view, Action::Shop(at, pick));
        }
        assert_eq!(helms(&drawn_rows(&sim, &view))[0][2], "bronze");
        click_action(
            &mut sim,
            &mut view,
            Action::Shop(at, ShopEdit::QueueAdd(bronze as u8)),
        );
        assert_eq!(sim.world.workshops()[&at].queue[0].recipe, bronze as u8);
    }

    #[test]
    fn a_kind_picked_from_the_list_goes_on_the_order_and_its_line() {
        use sim::material::{OAK, PINE};
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Carpenter);
        let beside = sim.world.citizens().iter().next().unwrap().1.pos;
        sim.world.submit(Command::AddGoods {
            at: beside,
            material: OAK,
            amount: 12,
        });
        sim.world.apply_pending();
        open_shop_page(&mut sim, &mut view, at);
        let chair = |rows: &[panels::PanelRow]| -> Vec<String> {
            let row = rows
                .iter()
                .find(|r| r.len() > 1 && r[0].1.starts_with("1 wood chair <- "))
                .expect("a chair row");
            row.iter().map(|c| c.1.clone()).collect()
        };
        let texts = |rows: &[panels::PanelRow]| -> Vec<String> {
            rows.iter().flatten().map(|c| c.1.clone()).collect()
        };
        assert_eq!(&chair(&drawn_rows(&sim, &view))[1..], ["Keep", "any wood"]);
        let open = Action::Shop(at, ShopEdit::KindList(0));
        click_action(&mut sim, &mut view, open);
        let listed = texts(&drawn_rows(&sim, &view));
        assert!(listed.contains(&"Any (chosen)".to_string()), "{listed:?}");
        assert!(listed.contains(&"oak wood 12".to_string()), "{listed:?}");
        click_action(
            &mut sim,
            &mut view,
            Action::Shop(at, ShopEdit::Kind(0, Some(OAK))),
        );
        let rows = drawn_rows(&sim, &view);
        assert_eq!(&chair(&rows)[1..], ["Keep", "oak wood"]);
        assert!(!texts(&rows).contains(&"oak wood 12".to_string()), "closed");
        let add = rows
            .iter()
            .find(|r| r.len() > 1 && r[0].1.starts_with("1 wood chair <- "))
            .unwrap();
        let (queue, keep) = (add[0].0.unwrap(), add[1].0.unwrap());
        click_action(&mut sim, &mut view, queue);
        click_action(&mut sim, &mut view, keep);
        assert_eq!(sim.world.queue_kind(at, 0), Some(OAK));
        assert_eq!(sim.world.keep_kind(at, 0), Some(OAK));
        let lines = texts(&drawn_rows(&sim, &view));
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("1. 1 wood chair, oak wood 0/1")),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("chair, oak wood: have ")),
            "{lines:?}"
        );
        // A kind chosen for another recipe stays listed when none is left.
        let pine = Action::Shop(at, ShopEdit::Kind(1, Some(PINE)));
        dispatch(&mut view, &mut sim, pine);
        click_action(&mut sim, &mut view, Action::Shop(at, ShopEdit::KindList(1)));
        let listed = texts(&drawn_rows(&sim, &view));
        assert!(
            listed.contains(&"pine wood 0 (chosen)".to_string()),
            "{listed:?}"
        );
        assert_eq!(chair(&drawn_rows(&sim, &view))[2], "oak wood");
    }

    #[test]
    fn the_smelter_page_queues_ore_first() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Smelter);
        open_shop_page(&mut sim, &mut view, at);
        let lines = side_lines(&sim, &view);
        let recipe = lines.iter().find(|l| l.1.contains(" <- ")).unwrap();
        assert_eq!(recipe.0, Some(Action::Shop(at, ShopEdit::QueueAdd(0))));
    }

    #[test]
    fn clicking_a_worker_allows_then_forbids_them() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Stonecutter);
        open_shop_page(&mut sim, &mut view, at);
        let (unassigned, _) = pages::worker_sections(&sim.world);
        let id = unassigned[0];
        let name = pages::name_of(&sim.world, id);
        click_line(&mut sim, &mut view, "Choose workers");
        click_line(&mut sim, &mut view, &format!("{name}:"));
        assert!(sim.world.workshops()[&at].allowed.contains(&id));
        assert!(
            side_lines(&sim, &view)
                .iter()
                .any(|l| l.1.starts_with(&name) && l.1.ends_with(", allowed"))
        );
        click_line(&mut sim, &mut view, &format!("{name}:"));
        assert!(sim.world.workshops()[&at].allowed.is_empty());
    }

    #[test]
    fn the_link_buttons_arm_linking_and_the_next_stockpile_click_links() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Stonecutter);
        let tile = stockpile_beside(&mut sim, at);
        open_shop_page(&mut sim, &mut view, at);
        for (label, link) in [("Input from", Link::TakeFrom), ("Product to", Link::GiveTo)] {
            click_line(&mut sim, &mut view, label);
            assert_eq!(view.linking, Some(link));
            assert!(
                side_lines(&sim, &view)
                    .iter()
                    .any(|l| l.1 == format!("{label}: click a stockpile"))
            );
            view.hover = Some(at);
            assert_eq!(
                view.click_site(&sim.world),
                None,
                "a workshop is no stockpile"
            );
            assert_eq!(view.linking, Some(link));
            view.hover = Some(tile);
            let command = view.click_site(&sim.world).expect("links");
            assert_eq!(view.linking, None);
            sim.world.submit(command);
            sim.world.apply_pending();
            assert!(sim.world.workshops()[&at].links(link).contains(&tile));
        }
        click_line(&mut sim, &mut view, "Input from");
        click_line(&mut sim, &mut view, "Input from");
        assert_eq!(view.linking, None, "the button again disarms");
        click_line(&mut sim, &mut view, "Input from");
        view.act(Action::Back);
        assert_eq!((view.linking, view.site_page.is_some()), (None, true));
        view.act(Action::Back);
        assert_eq!(view.site_page, None);
    }

    #[test]
    fn clicking_a_bedroom_opens_its_page_where_a_row_gives_the_room() {
        let mut sim = world_sim();
        let mut view = test_view();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let at = start.offset(3, 3, 0);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        assert_eq!(view.click_site(&sim.world), None);
        let Some(hud::SitePage::Bedroom(zone)) = view.site_page else {
            panic!("bedroom page");
        };
        assert_eq!(side_lines(&sim, &view)[0].1, "Bedroom");
        let (unassigned, _) = pages::sleeper_sections(&sim.world);
        let id = unassigned[0];
        let name = pages::name_of(&sim.world, id);
        click_line(&mut sim, &mut view, &name);
        assert_eq!(sim.world.zones().get(zone).unwrap().owner, Some(id));
        assert!(sim.world.zones().get(zone).unwrap().locked);
        click_line(&mut sim, &mut view, "Free the room");
        assert_eq!(sim.world.zones().get(zone).unwrap().owner, None);
    }

    #[test]
    fn a_click_on_a_chest_or_wardrobe_says_whose_it_is_and_what_is_in_it() {
        let mut sim = world_sim();
        let mut view = test_view();
        let id = sim.world.citizens().iter().next().unwrap().0;
        let at = sim.world.citizens().get(id).unwrap().pos.offset(3, 3, 0);
        sim.world.submit(Command::SetZone {
            area: Area::new(at, at.offset(2, 0, 0)),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        for (x, piece) in [Furniture::Chest, Furniture::Wardrobe]
            .into_iter()
            .enumerate()
        {
            let at = at.offset(x as i32, 0, 0);
            sim.world
                .put_made_for_tests(at, piece, sim::material::STEEL_BAR);
        }
        let click = |sim: &Sim, view: &mut View, x| {
            view.hover = Some(at.offset(x, 0, 0));
            assert_eq!(view.click_site(&sim.world), None);
            let lines = side_lines(sim, view);
            let text = lines.into_iter().map(|l| l.1).collect::<Vec<_>>().join("|");
            text.trim_end_matches("|Back").to_string()
        };
        assert_eq!(click(&sim, &mut view, 0), "Steel chest|Owner: nobody");
        assert!(click(&sim, &mut view, 2).starts_with("Bedroom"));
        let (zone, _) = sim.world.zone_at(at).unwrap();
        sim.world.submit(Command::AssignBedroom {
            zone,
            citizen: Some(id),
        });
        sim.world.apply_pending();
        let things = [sim::material::BONE_CARVING, sim::material::COPPER_COINS];
        sim.world.own_for_tests(id, &things);
        let name = pages::name_of(&sim.world, id);
        assert_eq!(
            click(&sim, &mut view, 0),
            format!("Steel chest|Owner: {name}|Bone carving, copper coin")
        );
        let spares = hud::spares_text(sim.world.pack_sets(id));
        assert_eq!(
            click(&sim, &mut view, 1),
            format!("Steel wardrobe|Owner: {name}|Clothes: {spares}")
        );
        view.selected = Some(id);
        let card = hud::card(&sim, &view).unwrap();
        assert_eq!(card.things, "Own things: bone carving, copper coin");
        assert!(
            card.clothes.ends_with(&format!("{spares} in the wardrobe")),
            "{}",
            card.clothes
        );
        sim.world.own_for_tests(id, &[]);
        assert_eq!(hud::card(&sim, &view).unwrap().things, "");
        assert!(click(&sim, &mut view, 0).ends_with("|Empty"));
    }

    #[test]
    fn a_guildhall_page_lists_the_guilds_and_none_and_gives_the_hall() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = sim
            .world
            .citizens()
            .iter()
            .next()
            .unwrap()
            .1
            .pos
            .offset(3, 3, 0);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Guildhall),
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        view.click_site(&sim.world);
        let Some(hud::SitePage::Zone(zone)) = view.site_page else {
            panic!("guildhall page");
        };
        let lines: Vec<String> = side_lines(&sim, &view).into_iter().map(|l| l.1).collect();
        assert_eq!(lines[0], "Guildhall");
        assert!(lines.contains(&"Guild: none".to_string()), "{lines:?}");
        assert!(lines.contains(&"None".to_string()), "{lines:?}");
        assert!(!lines.iter().any(|l| l.to_lowercase().contains("hauler")));
        assert_eq!(
            view.world_command(Action::GiveHall(zone, Some(3)), &sim.world),
            Some(Command::SetGuildhall { at, guild: Some(3) })
        );
        click_line(&mut sim, &mut view, "None");
        assert_eq!(sim.world.zones().get(zone).unwrap().guild, None);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Library),
        });
        sim.world.apply_pending();
        assert_eq!(
            view.world_command(Action::GiveHall(zone, None), &sim.world),
            None
        );
    }

    #[test]
    fn a_second_click_on_a_citizen_in_a_bedroom_opens_the_room() {
        let mut sim = world_sim();
        let mut view = test_view();
        let (id, start) = {
            let (id, c) = sim.world.citizens().iter().next().unwrap();
            (id, c.pos)
        };
        sim.world.submit(Command::SetZone {
            area: Area::single(start),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        view.hover = Some(start);
        assert!(!view.pick_citizen_or_site(&sim.world, Some(id)));
        assert_eq!(view.selected, Some(id));
        assert_eq!(view.site_page, None);
        assert!(view.pick_citizen_or_site(&sim.world, Some(id)));
        assert!(matches!(view.site_page, Some(hud::SitePage::Bedroom(_))));
        assert!(view.pick_citizen_or_site(&sim.world, None));
        assert_eq!(view.selected, None);
    }

    #[test]
    fn a_bedroom_page_says_what_it_needs_and_other_rooms_open_a_page() {
        let mut sim = world_sim();
        let mut view = test_view();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let at = start.offset(3, 3, 0);
        for (kind, y) in [(ZoneKind::Bedroom, 3), (ZoneKind::Dormitory, 6)] {
            sim.world.submit(Command::SetZone {
                area: Area::single(start.offset(3, y, 0)),
                zone: Some(kind),
            });
        }
        sim.world.apply_pending();
        view.hover = Some(at);
        view.click_site(&sim.world);
        let lines: Vec<String> = side_lines(&sim, &view).into_iter().map(|l| l.1).collect();
        assert!(
            lines.contains(&"Needs a bed inside it".to_string()),
            "{lines:?}"
        );
        assert!(lines.contains(&"Has no owner yet".to_string()), "{lines:?}");
        view.hover = Some(start.offset(3, 6, 0));
        view.click_site(&sim.world);
        assert!(matches!(view.site_page, Some(hud::SitePage::Zone(_))));
        let lines: Vec<String> = side_lines(&sim, &view).into_iter().map(|l| l.1).collect();
        assert_eq!(lines[0], "Dormitory");
        assert!(
            lines.contains(&"Needs a bed inside it".to_string()),
            "{lines:?}"
        );
    }

    #[test]
    fn a_room_page_button_orders_the_furniture_waiting_in_it() {
        let mut sim = world_sim();
        let mut view = test_view();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let at = start.offset(3, 3, 0);
        let bench = place_shop(&mut sim, WorkshopKind::Carpenter);
        sim.world.submit(Command::AddGoods {
            at: start,
            material: sim::material::WOOD,
            amount: 20,
        });
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.submit(Command::PlanFurniture {
            area: Area::single(at),
            furniture: sim::Furniture::Bed,
        });
        sim.world.apply_pending();
        view.hover = Some(at);
        view.click_site(&sim.world);
        click_line(&mut sim, &mut view, "Make missing furniture (1 waiting)");
        sim.world.apply_pending();
        assert_eq!(sim.world.workshops()[&bench].orders, 1);
        let lines: Vec<String> = side_lines(&sim, &view).into_iter().map(|l| l.1).collect();
        assert!(
            !lines.iter().any(|l| l.starts_with("Make missing")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_page_closes_when_its_workshop_is_gone() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        view.act(Action::PickLink(at, Link::GiveTo));
        view.drop_stale_page(&sim.world);
        assert_eq!(view.site_page, Some(hud::SitePage::Workshop(at)));
        view.site_page = Some(hud::SitePage::Workshop(at.offset(1, 0, 0)));
        view.drop_stale_page(&sim.world);
        assert_eq!((view.site_page, view.linking), (None, None));
    }

    #[test]
    fn workers_list_the_unassigned_first_each_best_crafter_first() {
        // Founders' skills come from history, so take the first world whose
        // founders differ in crafting rather than pin one seed.
        let crafting = |sim: &Sim| -> Vec<u8> {
            sim.world
                .citizens()
                .iter()
                .map(|(_, c)| c.skills.level(Labors::CRAFTING))
                .collect()
        };
        let mut sim = (1..20)
            .map(world_sim_seeded)
            .find(|sim| {
                let l = crafting(sim);
                l.len() >= 4 && l.iter().min() != l.iter().max()
            })
            .expect("a world whose founders differ in crafting");
        let a = place_shop(&mut sim, WorkshopKind::Stonecutter);
        let b = place_shop(&mut sim, WorkshopKind::Forge);
        let level = |sim: &Sim, id| {
            sim.world
                .citizens()
                .get(id)
                .unwrap()
                .skills
                .level(Labors::CRAFTING)
        };
        let (all, rest) = pages::worker_sections(&sim.world);
        assert!(rest.is_empty(), "nobody is assigned yet");
        let levels: Vec<u8> = all.iter().map(|&id| level(&sim, id)).collect();
        assert!(levels.len() >= 4, "{levels:?}");
        assert!(levels.windows(2).all(|w| w[0] >= w[1]), "{levels:?}");
        assert!(
            levels[0] > levels[levels.len() - 1],
            "skills differ: {levels:?}"
        );
        for w in all.windows(2) {
            if level(&sim, w[0]) == level(&sim, w[1]) {
                assert!(w[0] < w[1], "ties go by id");
            }
        }
        let best = all[0];
        let worst = all[all.len() - 1];
        for (at, citizen) in [(a, worst), (b, best)] {
            sim.world.submit(Command::SetAllowed {
                at,
                citizen,
                allowed: true,
            });
        }
        sim.world.apply_pending();
        let (unassigned, assigned) = pages::worker_sections(&sim.world);
        assert!(!unassigned.contains(&best) && !unassigned.contains(&worst));
        assert_eq!(assigned, vec![best, worst], "ranked by skill");
        assert_eq!(unassigned.len(), all.len() - 2);
        let mut view = test_view();
        open_shop_page(&mut sim, &mut view, a);
        click_line(&mut sim, &mut view, "Choose workers");
        let lines: Vec<String> = side_lines(&sim, &view).into_iter().map(|l| l.1).collect();
        let at = |s: &str| lines.iter().position(|l| l == s).unwrap();
        assert!(at("Unassigned") < at("Assigned"));
        let first = pages::name_of(&sim.world, unassigned[0]);
        assert!(lines[at("Unassigned") + 1].starts_with(&first));
        let top = pages::name_of(&sim.world, best);
        assert!(lines[at("Assigned") + 1].starts_with(&top));
    }

    #[test]
    fn bedroom_list_puts_citizens_without_a_bedroom_first_in_panel_order() {
        let mut sim = world_sim();
        let start = sim.world.citizens().iter().next().unwrap().1.pos;
        let at = start.offset(3, 3, 0);
        sim.world.submit(Command::SetZone {
            area: Area::single(at),
            zone: Some(ZoneKind::Bedroom),
        });
        sim.world.apply_pending();
        let zone = sim.world.zone_at(at).unwrap().0;
        let order: Vec<CitizenId> = hud::citizen_lines(&sim.world, false)
            .into_iter()
            .map(|l| l.0)
            .collect();
        let (all, none) = pages::sleeper_sections(&sim.world);
        assert!(none.is_empty());
        assert_eq!(all, order, "panel order inside a section");
        let owner = order[1];
        sim.world.submit(Command::AssignBedroom {
            zone,
            citizen: Some(owner),
        });
        sim.world.apply_pending();
        let (unassigned, housed) = pages::sleeper_sections(&sim.world);
        assert_eq!(housed, vec![owner]);
        let rest: Vec<CitizenId> = order.iter().copied().filter(|&c| c != owner).collect();
        assert_eq!(unassigned, rest);
    }

    #[test]
    fn hover_text_never_names_a_key() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        let tile = stockpile_beside(&mut sim, at);
        open_shop_page(&mut sim, &mut view, at);
        for p in [at, tile] {
            view.hover = Some(p);
            let text = hud::info_text(&sim, &view);
            assert!(!text.contains("Shift"), "{text}");
        }
        view.hover = Some(at);
        assert!(hud::info_text(&sim, &view).contains(&format!(
            "recipe 1 of {})",
            WorkshopKind::Forge.base_recipes().len()
        )));
        view.hover = Some(tile);
        click_line(&mut sim, &mut view, "Input from");
        let command = view.click_site(&sim.world).expect("links");
        sim.world.submit(command);
        sim.world.apply_pending();
        let text = hud::info_text(&sim, &view);
        assert!(text.contains("Input for the forge"), "{text}");
    }

    #[test]
    fn hovering_a_job_above_reach_says_which_step_it_needs() {
        let mut sim = world_sim();
        let mut view = test_view();
        let mut map = sim::Map::new(
            1,
            1,
            1,
            sim::Tile::new(sim::material::STONE, sim::Shape::Wall),
        );
        for (x, y) in (0..6).flat_map(|x| (0..4).map(move |y| (x, y))) {
            map.set(
                Pos::new(x, y, 5),
                sim::Tile::new(sim::material::STONE, sim::Shape::Floor),
            );
        }
        map.reveal_from([Pos::new(0, 0, 5)]);
        sim.world = World::new(map);
        let start = Pos::new(0, 0, 5);
        sim.world.submit(Command::SpawnCitizen { at: start });
        let target = Pos::new(3, 2, 6);
        sim.world.submit(Command::Designate {
            area: Area::single(target),
            order: sim::DigOrder::new(sim::DigKind::Floor),
        });
        sim.world.apply_pending();
        view.hover = Some(target);
        let text = hud::info_text(&sim, &view);
        assert!(text.contains("Needs a stool\nNone free\nWaits"), "{text}");
        sim.world.submit(Command::AddItem {
            at: start,
            kind: sim::ItemKind::Stool,
            material: sim::material::WOOD,
        });
        sim.world.apply_pending();
        let text = hud::info_text(&sim, &view);
        assert!(text.contains("Needs a stool"), "{text}");
        assert!(!text.contains("None free"), "{text}");
        sim.world.submit(Command::AddItem {
            at: start,
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        sim.world.apply_pending();
        let id = sim.world.citizens().iter().next().unwrap().0;
        let mut said = String::new();
        for _ in 0..600 {
            sim.world.step();
            let c = sim.world.citizens().get(id).unwrap();
            if c.climb.is_some_and(|k| k.up) {
                said = hud::doing(&sim.world, id, c);
                break;
            }
        }
        assert!(said.contains(", up on a stool"), "{said}");
    }

    #[test]
    fn the_side_panel_and_help_are_scrolling_lists() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = bevy::ecs::world::World::new();
        world
            .run_system_once(|mut commands: Commands| spawn_panels(&mut commands))
            .unwrap();
        let mut lists = world.query_filtered::<Entity, With<SideList>>();
        let side = lists.single(&world).unwrap();
        scroll::assert_has_bar(&mut world, side);
        assert!(world.get::<scroll::Scroll>(side).unwrap().measured);
        let mut help = world.query_filtered::<&Children, With<HelpPanel>>();
        let wrapper = help.single(&world).unwrap();
        let viewport = wrapper[0];
        scroll::assert_has_bar(&mut world, viewport);
    }

    #[test]
    fn the_workshop_page_edits_ingredients_burrow_input_and_skill_range_by_click() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Brewery);
        view.act(Action::Panel(Panel::Citizens));
        open_shop_page(&mut sim, &mut view, at);
        let shop = |sim: &Sim| sim.world.workshops()[&at].clone();
        assert!(!shop(&sim).burrow_input);
        click_line(&mut sim, &mut view, "Burrow only");
        assert!(shop(&sim).burrow_input);
        let lines = side_lines(&sim, &view);
        assert!(lines.iter().any(|l| l.1 == "Burrow only: on"));
        assert!(shop(&sim).refused.is_empty());
        let takes: Vec<String> = lines
            .iter()
            .filter(|l| matches!(l.0, Some(Action::Shop(_, ShopEdit::Ingredient(_)))))
            .map(|l| l.1.clone())
            .collect();
        assert_eq!(takes.len(), 8, "{takes:?}");
        assert!(takes.iter().all(|t| t.ends_with(": on")));
        click_line(&mut sim, &mut view, &takes[0]);
        assert_eq!(shop(&sim).refused.len(), 1);
        click_line(&mut sim, &mut view, &takes[0].replace(": on", ": off"));
        assert!(shop(&sim).refused.is_empty());
        let before = shop(&sim);
        click_after(&mut sim, &mut view, "Crafting skill", "least", "+");
        assert_eq!(
            shop(&sim).min_skill,
            (before.min_skill + 1).min(sim::MAX_LEVEL)
        );
        click_after(&mut sim, &mut view, "Crafting skill", "least", "-");
        assert_eq!(shop(&sim).min_skill, before.min_skill);
        click_after(&mut sim, &mut view, "Crafting skill", "most", "-");
        assert_eq!(shop(&sim).max_skill, before.max_skill.saturating_sub(1));
        click_after(&mut sim, &mut view, "Crafting skill", "most", "+");
        assert_eq!(shop(&sim).max_skill, before.max_skill);
        let lines = side_lines(&sim, &view);
        assert!(lines.iter().any(|l| l.1.starts_with("Crafting skill ")));
    }

    #[test]
    fn every_category_opens_its_tray_and_the_build_tray_hides_extra_workshops() {
        let world = new_sim(1, AREA).world;
        for &(category, ..) in &CATEGORIES {
            let mut view = test_view();
            view.act(Action::Category(category));
            assert_eq!(view.category, Some(category));
            let shown = CATEGORIES
                .iter()
                .find(|c| c.0 == category)
                .unwrap()
                .2
                .iter()
                .filter(|&&(t, _)| view.shown(&world, Action::Pick(t)))
                .count();
            assert!(shown > 0, "{category:?} shows nothing");
            view.act(Action::Category(category));
            assert_eq!(view.category, None, "a second click closes it");
        }
        let mut view = test_view();
        view.act(Action::Category(Category::Build));
        assert!(view.shown(&world, Action::MoreShops));
        let count = |view: &View| {
            PIECES
                .iter()
                .filter(|&&p| view.shown(&world, Action::Pick(Tool::Build(p))))
                .count()
        };
        let few = count(&view);
        view.act(Action::MoreShops);
        assert!(view.more_shops);
        assert_eq!(count(&view), few + extra_shops());
        view.act(Action::MoreShops);
        assert!(!view.more_shops);
        assert_eq!(count(&view), few);
        view.act(Action::Category(Category::Dig));
        assert!(!view.shown(&world, Action::MoreShops));
    }

    #[test]
    fn every_tool_is_reachable_from_a_tray() {
        let tools: Vec<Tool> = CATEGORIES
            .iter()
            .flat_map(|c| c.2.iter())
            .map(|t| t.0)
            .collect();
        for tool in [
            Tool::Fertilize(true),
            Tool::Fertilize(false),
            Tool::Soil(true),
            Tool::Soil(false),
            Tool::Zone(Some(ZoneKind::Hospital)),
            Tool::Build(Piece::Furniture(Furniture::CompostBin)),
        ] {
            assert!(tools.contains(&tool), "{tool:?} has no button");
        }
        for &(tool, _) in CATEGORIES.iter().flat_map(|c| c.2.iter()) {
            assert!(tool.category().is_some(), "{tool:?}");
        }
        let land = CATEGORIES
            .iter()
            .find(|c| c.2.iter().any(|t| t.0 == Tool::Soil(true)))
            .unwrap();
        assert_eq!(land.0, Category::Zones);
    }

    #[test]
    fn the_menu_holds_its_buttons_and_esc_opens_and_closes_it() {
        let names: Vec<Action> = menu_buttons().iter().map(|b| b.0).collect();
        for want in [
            Action::QuickSave,
            Action::QuickLoad,
            Action::Panel(Panel::Settings),
            Action::ToggleHelp,
            Action::ToTitle,
        ] {
            assert!(names.contains(&want), "{want:?}");
        }
        let mut view = test_view();
        view.act(Action::Menu);
        assert!(view.menu);
        view.act(Action::Back);
        assert!(!view.menu);
        view.act(Action::Menu);
        view.act(Action::Menu);
        assert!(!view.menu);
        view.act(Action::Menu);
        view.act(Action::Tool(Tool::Dig(DigKind::Floor)));
        view.act(Action::Back);
        assert!(!view.menu, "Esc closes the menu first");
        assert_eq!(view.tool, Tool::Dig(DigKind::Floor));
    }

    /// Follow keeps the camera and the level on the selected citizen each
    /// frame as they walk, and closing the card stops it.
    #[test]
    fn follow_keeps_the_camera_on_the_citizen_as_they_move() {
        let mut sim = world_sim();
        let mut view = test_view();
        view.act(Action::ToggleFollow);
        assert!(!view.follow, "nobody to follow");
        let mut map = sim::Map::new(
            1,
            1,
            1,
            sim::Tile::new(sim::material::STONE, sim::Shape::Wall),
        );
        for x in 0..6 {
            map.set(
                Pos::new(x, 0, 5),
                sim::Tile::new(sim::material::STONE, sim::Shape::Floor),
            );
        }
        map.reveal_from([Pos::new(0, 0, 5)]);
        sim.world = World::new(map);
        sim.world.submit(Command::SpawnCitizen {
            at: Pos::new(0, 0, 5),
        });
        sim.world.submit(Command::Designate {
            area: Area::single(Pos::new(6, 0, 5)),
            order: sim::DigOrder::new(sim::DigKind::Floor),
        });
        sim.world.submit(Command::AddItem {
            at: Pos::new(5, 0, 5),
            kind: sim::ItemKind::Pick,
            material: sim::material::STONE,
        });
        sim.world.apply_pending();
        let id = sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut view, &mut sim, Action::SelectCitizen(id));
        view.look_at = None;
        dispatch(&mut view, &mut sim, Action::ToggleFollow);
        assert!(view.follow);
        assert!(view.active(Action::ToggleFollow));
        let start = sim.world.citizens().get(id).unwrap().pos;
        let mut moved = false;
        for _ in 0..2_000 {
            sim.world.step();
            view.keep_on_followed(&sim.world);
            let now = sim.world.citizens().get(id).unwrap().pos;
            assert_eq!((view.look_at.take(), view.z), (Some(now), now.z));
            moved |= now != start;
        }
        assert!(moved, "the citizen walked somewhere");
        view.act(Action::CloseCard);
        assert!(!view.follow);
        view.keep_on_followed(&sim.world);
        assert_eq!(view.look_at, None);
    }

    #[test]
    fn a_citizen_row_opens_the_card_and_close_clears_it() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        assert!(hud::card(&sim, &view).is_none());
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.act(Action::SelectCitizen(id));
        let card = hud::card(&sim, &view).expect("a card");
        assert!(!card.name.is_empty());
        assert!(card.debug.is_empty(), "debug is off");
        view.card_tab = ui::inspector::CardTab::Gear;
        let page = ui::inspector::page(&sim, &view).expect("a page");
        assert!(format!("{page:?}").contains(&card.clothes));
        view.act(Action::ToggleDebug);
        assert!(!hud::card(&sim, &view).unwrap().debug.is_empty());
        view.act(Action::CloseCard);
        assert!(hud::card(&sim, &view).is_none());
    }

    #[test]
    fn the_doctor_button_toggles_the_selected_citizen() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        assert_eq!(view.world_command(Action::ToggleDoctor, &sim.world), None);
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(id);
        for on in [true, false] {
            let command = view
                .world_command(Action::ToggleDoctor, &sim.world)
                .unwrap();
            assert_eq!(command, Command::SetDoctor { citizen: id, on });
            sim.world.submit(command);
            sim.world.apply_pending();
            assert_eq!(sim.world.citizens().get(id).unwrap().doctor, on);
        }
    }

    #[test]
    fn the_hospital_zone_button_paints_a_hospital() {
        let mut view = test_view();
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(1, 1, 0));
        view.act(Action::Pick(Tool::Zone(Some(ZoneKind::Hospital))));
        assert!(view.tool.drags());
        assert_eq!(
            view.command(area),
            Some(Command::SetZone {
                area,
                zone: Some(ZoneKind::Hospital)
            })
        );
    }

    #[test]
    fn f12_toggles_debug_and_the_key_table_has_eighty_three_bindings() {
        assert_eq!(KEYS.len(), 83);
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::F12, Action::ToggleDebug))
        );
        let mut view = test_view();
        assert!(!view.debug);
        view.act(Action::ToggleDebug);
        assert!(view.debug);
        view.act(Action::ToggleDebug);
        assert!(!view.debug);
    }

    #[test]
    fn opening_build_after_shift_x_leaves_the_select_tool() {
        let mut view = test_view();
        view.act(Action::Tool(Tool::Fell(true)));
        assert_eq!(view.tool, Tool::Fell(true));
        view.act(Action::Category(Category::Build));
        assert_eq!(view.category, Some(Category::Build));
        assert_eq!(view.tool, Tool::Select);
    }

    fn in_category(category: Category, tool: Tool) -> bool {
        CATEGORIES
            .iter()
            .find(|c| c.0 == category)
            .is_some_and(|c| c.2.iter().any(|&(t, _)| t == tool))
    }

    #[test]
    fn flatten_is_in_the_dig_row_and_a_drag_sends_the_order() {
        let area = Area::new(Pos::new(0, 0, 3), Pos::new(2, 2, 3));
        let mut view = test_view();
        let dig = CATEGORIES.iter().find(|c| c.0 == Category::Dig).unwrap();
        assert!(dig.2.contains(&(Tool::Flatten, "Flatten")));
        view.act(Action::Pick(Tool::Flatten));
        assert_eq!(view.tool, Tool::Flatten);
        assert!(view.tool.drags());
        assert_eq!(view.command(area), Some(Command::Flatten { area }));
    }

    #[test]
    fn replace_and_engrave_are_buttons_and_drags_send_their_orders() {
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(2, 2, 0));
        let mut view = test_view();
        assert!(in_category(Category::Build, Tool::Replace));
        view.act(Action::Pick(Tool::Replace));
        assert_eq!(view.tool, Tool::Replace);
        assert!(view.tool.drags());
        assert_eq!(
            view.command(area),
            Some(Command::PlanReplace {
                area,
                material: None
            })
        );
        for on in [true, false] {
            let tool = Tool::Engrave(on);
            assert!(in_category(Category::Orders, tool));
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert!(view.tool.drags());
            assert_eq!(view.command(area), Some(Command::MarkEngrave { area, on }));
        }
        view.act(Action::Tool(Tool::Engrave(true)));
        view.act(Action::Tool(Tool::Engrave(true)));
        assert_eq!(
            view.tool,
            Tool::Engrave(false),
            "the key flips engrave and unmark"
        );
        assert_eq!(Tool::Engrave(true).name(), "Engrave");
        assert_eq!(Tool::Engrave(false).name(), "Unmark engraving");
    }

    #[test]
    fn the_temple_tavern_and_jail_zones_and_the_depot_and_offering_place_are_buttons() {
        let area = Area::new(Pos::new(0, 0, 0), Pos::new(1, 1, 0));
        let mut view = test_view();
        for kind in [ZoneKind::Temple, ZoneKind::Tavern, ZoneKind::Jail] {
            let tool = Tool::Zone(Some(kind));
            assert!(in_category(Category::Zones, tool), "{kind:?}");
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
            assert_eq!(
                view.command(area),
                Some(Command::SetZone {
                    area,
                    zone: Some(kind)
                })
            );
        }
        for furniture in [Furniture::Depot, Furniture::OfferingPlace] {
            let tool = Tool::Build(Piece::Furniture(furniture));
            assert!(PIECES.contains(&Piece::Furniture(furniture)));
            assert!(in_category(Category::Build, tool), "{furniture:?}");
            view.act(Action::Pick(tool));
            assert_eq!(view.tool, tool);
        }
        assert_eq!(PIECES.len(), 72);
    }

    #[test]
    fn the_two_and_a_half_d_toggle_is_a_button_and_the_backquote_key() {
        assert!(
            KEYS.iter()
                .any(|k| (k.1, k.2) == (KeyCode::Backquote, Action::Toggle25d))
        );
        let mut view = test_view();
        assert!(!view.deep);
        view.act(Action::Toggle25d);
        assert!(view.deep);
        assert!(view.active(Action::Toggle25d));
        view.act(Action::Toggle25d);
        assert!(!view.deep);
        assert!(!view.active(Action::Toggle25d));
        let sim = new_sim(1, AREA);
        assert!(
            view.world_command(Action::Toggle25d, &sim.world).is_none(),
            "a view change sends no command"
        );
    }

    #[test]
    fn the_iso_view_has_a_toggle_and_two_turn_keys_that_send_no_command() {
        for (key, action) in [
            (KeyCode::Backquote, Action::ToggleIso),
            (KeyCode::Comma, Action::TurnLeft),
            (KeyCode::Period, Action::TurnRight),
        ] {
            assert!(
                KEYS.iter().any(|k| (k.1, k.2) == (key, action)),
                "{action:?}"
            );
        }
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        assert!(!view.iso && !view.deep, "top-down stays the default");
        view.act(Action::ToggleIso);
        assert!(view.iso && view.active(Action::ToggleIso));
        view.act(Action::TurnLeft);
        assert_eq!(view.rot, 3, "left from north is west");
        view.act(Action::TurnRight);
        view.act(Action::TurnRight);
        assert_eq!(view.rot, 1);
        view.act(Action::TurnLeft);
        view.act(Action::TurnLeft);
        assert_eq!(view.rot, 3, "turning left from north wraps to west");
        for _ in 0..4 {
            view.act(Action::TurnRight);
        }
        assert_eq!(view.rot, 3);
        for action in [Action::ToggleIso, Action::TurnLeft, Action::TurnRight] {
            assert!(view.world_command(action, &sim.world).is_none());
        }
        view.act(Action::ToggleIso);
        assert!(!view.iso);
    }

    #[test]
    fn a_world_point_and_its_tile_agree_in_both_views_at_every_turn() {
        let size = (64, 48, 16);
        for (iso, rot, up) in [
            (false, 0, 0.0),
            (true, 0, 96.0),
            (true, 1, 96.0),
            (true, 2, 0.0),
            (true, 3, 128.0),
        ] {
            for tile in [(0.5, 0.5), (63.5, 47.5), (20.25, 7.75)] {
                let at = world_of((iso, rot), size, tile, up);
                let back = tile_of((iso, rot), size, at, up);
                assert!(
                    (back.0 - tile.0).abs() < 1e-3 && (back.1 - tile.1).abs() < 1e-3,
                    "{iso} {rot} {tile:?}"
                );
            }
        }
    }

    fn picking_map() -> Map {
        let mut map = Map::new(16, 16, 6, sim::Tile::new(sim::material::STONE, Shape::Open));
        for x in 0..16 {
            for y in 0..16 {
                map.set(
                    Pos::new(x, y, 2),
                    sim::Tile::new(sim::material::STONE, Shape::Floor),
                );
            }
        }
        map.set(
            Pos::new(8, 8, 3),
            sim::Tile::new(sim::material::STONE, Shape::Wall),
        );
        map
    }

    #[test]
    fn the_iso_pointer_hits_a_wall_by_its_top_and_a_floor_by_its_face_at_every_turn() {
        let map = picking_map();
        let mut view = test_view();
        view.iso = true;
        view.z = 3;
        for rot in 0..4 {
            view.rot = rot;
            let floor = Pos::new(4, 11, 2);
            let at = tile_world(&view, &map, floor);
            assert_eq!(pick_through(&view, &map, at), Some(floor), "turn {rot}");
            let wall = Pos::new(8, 8, 3);
            let top = tile_world(&view, &map, wall);
            assert_eq!(pick_through(&view, &map, top), Some(wall), "turn {rot}");
            let off = top + Vec2::new(0.0, 8.0 * render::iso::Z as f32);
            assert_ne!(pick_through(&view, &map, off), Some(wall), "turn {rot}");
        }
    }

    #[test]
    fn crowns_above_the_cut_show_away_from_the_focus_and_the_pointer_passes_through_them() {
        let sim = new_sim(1, AREA);
        let mut view = test_view();
        view.iso = true;
        view.z = SURFACE;
        let mut app = App::new();
        app.insert_resource(sim)
            .insert_resource(view)
            .insert_resource(MapArt {
                art: Box::new(render::Baked::new()),
                chunks: Vec::new(),
                chunks_wide: AREA,
                cache: render::LevelCache::default(),
                drawn: None,
                turning: Turning::default(),
            })
            .init_resource::<Canopy>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, canopy);
        // The screen centre is the focus with no tile hovered: far off.
        app.world_mut()
            .spawn((Transform::from_xyz(1e6, 1e6, 0.0), MainCamera));
        let parts = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query::<(Entity, &Transform, &Visibility, &AboveCut)>();
            let mut out: Vec<_> = q
                .iter(app.world())
                .map(|(e, t, v, _)| (e, t.translation, *v != Visibility::Hidden))
                .collect();
            out.sort_by_key(|p| p.0);
            out
        };
        let ids = |p: &[(Entity, Vec3, bool)]| p.iter().map(|p| p.0).collect::<Vec<_>>();
        let mut before = Vec::new();
        for rot in 0..4 {
            let mut view = app.world_mut().resource_mut::<View>();
            (view.rot, view.seen) = (rot, None);
            app.update();
            let all = parts(&mut app);
            assert!(!all.is_empty() && all.iter().all(|p| p.2), "turn {rot}");
            let places: Vec<_> = all.iter().map(|p| p.1).collect();
            assert_ne!(places, before, "the crowns turn with the view, turn {rot}");
            before = places;
            // The highest sprite over a floor tile: the pointer there
            // hits the tile behind, not the crown.
            let world = app.world();
            let (map, view) = (
                world.resource::<Sim>().world.map(),
                world.resource::<View>(),
            );
            let (top, under) = all
                .iter()
                .filter_map(|&(e, at, _)| {
                    pick_through(view, map, at.truncate()).map(|hit| ((e, at), hit))
                })
                .max_by(|a, b| a.0.1.y.total_cmp(&b.0.1.y))
                .expect("a crown over the map");
            assert_eq!(under.z, view.z, "turn {rot}");
            assert_eq!(
                pick_through(view, map, tile_world(view, map, under)),
                Some(under),
                "turn {rot}"
            );
            app.world_mut().resource_mut::<View>().seen = Some(under);
            app.update();
            let near = parts(&mut app);
            assert_eq!(ids(&near), ids(&all), "the pointer spawns nothing anew");
            assert!(near.iter().any(|p| p.0 == top.0 && !p.2), "turn {rot}");
            assert!(near.iter().any(|p| p.2), "only round the focus, turn {rot}");
            app.world_mut().resource_mut::<View>().seen = None;
            app.update();
            assert_eq!(parts(&mut app), all, "turn {rot}");
        }
        let marked = |app: &mut App| {
            let mut q = app.world_mut().query_filtered::<&Sprite, With<AboveCut>>();
            let red = render::iso::tree_rect(
                render::TreeLook {
                    part: sim::TreePart::Crown,
                    marked: true,
                    cave: false,
                    wood: sim::material::WOOD,
                    form: 0,
                },
                32,
            );
            q.iter(app.world())
                .any(|s| s.rect.is_some_and(|r| r.min.x == red.0 as f32))
        };
        assert!(!marked(&mut app));
        let mut sim = app.world_mut().resource_mut::<Sim>();
        let (sx, sy, sz) = sim.world.map().size();
        sim.world.submit(Command::MarkTrees {
            area: Area::new(Pos::new(0, 0, 0), Pos::new(sx - 1, sy - 1, sz - 1)),
            on: true,
        });
        sim.world.apply_pending();
        app.update();
        assert!(marked(&mut app), "a marked tree is drawn marked at once");
        let crowns = parts(&mut app).len();
        app.world_mut().resource_mut::<View>().z += 1;
        app.update();
        assert!(parts(&mut app).len() < crowns, "the cut moved up a level");
        app.world_mut().resource_mut::<View>().iso = false;
        app.update();
        assert!(parts(&mut app).is_empty());
    }

    #[test]
    fn marks_are_squares_top_down_and_diamonds_in_iso_and_sit_on_wall_tops() {
        let map = picking_map();
        let mut view = test_view();
        let flat = Flat(Handle::<Image>::default().clone());
        let mut sprite = Sprite::from_color(Color::WHITE, Vec2::splat(1.0));
        mark(&view, &flat, &mut sprite, 1.0);
        assert_eq!(sprite.custom_size, Some(Vec2::splat(TILE as f32)));
        view.iso = true;
        mark(&view, &flat, &mut sprite, 1.5);
        assert_eq!(sprite.custom_size, Some(Vec2::new(96.0, 48.0)));
        view.z = 3;
        let wall = tile_world(&view, &map, Pos::new(8, 8, 3));
        let floor = tile_world(&view, &map, Pos::new(8, 8, 2));
        assert_eq!(wall.x, floor.x);
        assert_eq!(
            wall.y - floor.y,
            2.0 * render::iso::Z as f32
                - (render::iso::feet(Shape::Floor, 2) - 2 * render::iso::Z) as f32
        );
    }

    #[test]
    fn the_iso_pointer_sees_nothing_off_the_map_or_in_air_over_nothing() {
        let map = picking_map();
        let mut view = test_view();
        view.iso = true;
        view.z = 3;
        assert_eq!(pick_through(&view, &map, Vec2::new(9000.0, 9000.0)), None);
        view.z = 1;
        assert_eq!(pick_through(&view, &map, Vec2::ZERO), None);
    }

    #[test]
    fn a_drag_box_in_iso_is_a_parallelogram_around_its_tiles() {
        let map = picking_map();
        let mut view = test_view();
        view.iso = true;
        view.z = 2;
        for rot in 0..4 {
            view.rot = rot;
            let c = corners(&view, &map, Pos::new(3, 4, 2), Pos::new(6, 5, 2));
            let (e1, e2) = (c[1] - c[0], c[3] - c[0]);
            assert_eq!(c[2] - c[1], e2, "opposite sides are parallel, turn {rot}");
            assert_eq!(e1.x.abs(), 4.0 * 32.0, "four tiles along x, turn {rot}");
            assert_eq!(e2.x.abs(), 2.0 * 32.0, "two tiles along y, turn {rot}");
            let mid = (c[0] + c[2]) / 2.0;
            let up = render::iso::feet(Shape::Floor, 2) as f32;
            let centre = world_of((true, rot), map.size(), (5.0, 5.0), up);
            assert!((mid - centre).length() < 1e-3, "turn {rot}");
        }
    }

    #[test]
    fn creatures_stay_where_they_are_in_the_top_down_view_and_stand_on_their_tile_in_iso() {
        let sim = new_sim(1, AREA);
        let map = sim.world.map();
        let size = map.size();
        let mut view = test_view();
        let at = Vec3::new(40.0, -72.0, 9.5);
        assert_eq!(placed(&view, map, at, view.z, 32.0), at);
        view.iso = true;
        for rot in 0..4 {
            view.rot = rot;
            let on = placed(&view, map, at, view.z, 32.0);
            let (tx, ty) = tile_of((false, 0), size, at.truncate(), 0.0);
            let feet = on.truncate() - Vec2::Y * (32.0 * iso_view::GROW / 2.0 - 3.0);
            let tile = tile_of(
                (true, rot),
                size,
                feet,
                render::iso::feet(Shape::Floor, view.z) as f32,
            );
            assert!(
                (tile.0 - tx).abs() < 0.6 && (tile.1 - ty).abs() < 0.6,
                "turn {rot}: {tile:?} vs {tx},{ty}"
            );
            assert!(on.z > 0.0 && on.z < 5.0, "under the markers");
        }
        view.rot = 0;
        let (a, b) = (
            placed(&view, map, Vec3::new(0.0, -200.0, 0.0), 0, 32.0),
            placed(&view, map, Vec3::new(0.0, 200.0, 0.0), 0, 32.0),
        );
        assert!(a.z > b.z, "the one further down the map is in front");
    }

    #[test]
    fn the_posts_panel_lists_each_post_and_appoints_and_removes_by_click() {
        let mut sim = new_sim(1, AREA);
        let mut view = test_view();
        view.act(Action::Panel(Panel::Posts));
        assert_eq!(Post::ALL.len(), 8);
        let lines: Vec<(Option<Action>, String)> = post_rows(&sim.world, view.post)
            .into_iter()
            .flatten()
            .collect();
        for post in Post::ALL.into_iter().filter(|p| p.appointable()) {
            assert!(
                lines
                    .iter()
                    .any(|(a, _)| *a == Some(Action::PickPost(post))),
                "{post:?} is a button"
            );
        }
        assert!(
            !lines
                .iter()
                .any(|(a, _)| *a == Some(Action::PickPost(Post::Noble))),
            "the noble is not the player's to appoint"
        );
        let post = Post::Sheriff;
        view.act(Action::PickPost(post));
        let who = sim.world.citizens().iter().next().unwrap().0;
        let lines: Vec<(Option<Action>, String)> = post_rows(&sim.world, view.post)
            .into_iter()
            .flatten()
            .collect();
        assert!(
            lines
                .iter()
                .any(|(a, _)| *a == Some(Action::Appoint(post, who)))
        );
        assert!(
            !lines
                .iter()
                .any(|(a, _)| matches!(a, Some(Action::Dismiss(_))))
        );
        dispatch(&mut view, &mut sim, Action::Appoint(post, who));
        sim.world.apply_pending();
        assert_eq!(sim.world.holder(post), Some(who));
        let lines: Vec<(Option<Action>, String)> = post_rows(&sim.world, view.post)
            .into_iter()
            .flatten()
            .collect();
        assert!(lines.iter().any(|(a, _)| *a == Some(Action::Dismiss(post))));
        dispatch(&mut view, &mut sim, Action::Dismiss(post));
        sim.world.apply_pending();
        assert_eq!(sim.world.holder(post), None);
    }

    fn crime(solved: bool, fate: Option<sim::Fate>, culprit: CitizenId) -> sim::Crime {
        sim::Crime {
            id: 7,
            kind: sim::CrimeKind::Theft,
            tick: 0,
            at: Pos::new(0, 0, 0),
            culprit,
            culprit_name: "Tester".to_string(),
            victim: None,
            witnesses: Vec::new(),
            progress: 0,
            solved,
            fate,
        }
    }

    #[test]
    fn the_posts_panel_shows_the_elected_leader_with_nothing_to_appoint_or_remove() {
        let mut sim = new_sim(1, AREA);
        let view = test_view();
        while sim.world.holder(Post::Leader).is_none() {
            sim.world.step();
        }
        let leader = sim.world.holder(Post::Leader).unwrap();
        let lines: Vec<(Option<Action>, String)> = post_rows(&sim.world, view.post)
            .into_iter()
            .flatten()
            .collect();
        assert!(
            !lines.iter().any(|(a, _)| matches!(
                a,
                Some(
                    Action::PickPost(Post::Leader)
                        | Action::Dismiss(Post::Leader)
                        | Action::Appoint(Post::Leader, _)
                )
            )),
            "the leader is not the player's to pick"
        );
        assert!(
            !lines.iter().any(|(a, _)| matches!(
                a,
                Some(Action::Appoint(_, who)) if *who == leader
            )),
            "nor moved to another post"
        );
        assert!(
            lines
                .iter()
                .any(|(_, l)| l.starts_with("Next election in "))
        );
        assert!(
            lines
                .iter()
                .any(|(a, l)| *a == Some(Action::SelectCitizen(leader)) && l.contains(" vote"))
        );
    }

    #[test]
    fn a_solved_crime_offers_jail_exile_and_pardon_and_each_click_sends_the_sentence() {
        let sim = new_sim(1, AREA);
        let who = sim.world.citizens().iter().next().unwrap().0;
        let open = crime_rows(&sim.world, &crime(false, None, who));
        let flat: Vec<_> = open.iter().flatten().collect();
        assert!(flat.iter().any(|(_, l)| l == "Seen by no one"));
        assert!(flat.iter().any(|(_, l)| l.contains("Appoint a sheriff")));
        assert!(
            !flat
                .iter()
                .any(|(a, _)| matches!(a, Some(Action::Sentence(..))))
        );
        let done = crime_rows(&sim.world, &crime(true, Some(sim::Fate::Pardoned), who));
        assert!(
            !done.iter().flatten().any(|(a, _)| a.is_some()),
            "a judged crime has no buttons"
        );
        let rows = crime_rows(&sim.world, &crime(true, None, who));
        let buttons: Vec<Action> = rows.iter().flatten().filter_map(|(a, _)| *a).collect();
        assert_eq!(
            buttons,
            [
                Action::Sentence(7, sim::Verdict::Exile),
                Action::Sentence(7, sim::Verdict::Pardon)
            ],
            "with no cell free the jail lines are not buttons"
        );
        let labels: Vec<_> = rows.iter().flatten().map(|(_, l)| l.clone()).collect();
        for days in sim::JAIL_CHOICES {
            assert!(labels.contains(&format!("Jail {days} days")));
        }
        let view = test_view();
        for verdict in [
            sim::Verdict::Exile,
            sim::Verdict::Pardon,
            sim::Verdict::Jail(3),
        ] {
            assert_eq!(
                view.world_command(Action::Sentence(7, verdict), &sim.world),
                Some(Command::Sentence { crime: 7, verdict })
            );
        }
    }

    #[test]
    fn the_justice_page_switches_the_judge_and_sets_the_days_by_mouse() {
        let mut sim = new_sim(1, AREA);
        let view = test_view();
        let click = |sim: &mut Sim, label: &str, nth: usize| {
            let rows = justice_rows(&sim.world, None);
            let row = rows
                .iter()
                .find(|r| r.iter().any(|(_, l)| l.starts_with(label)))
                .unwrap_or_else(|| panic!("no {label}"));
            let action = row
                .iter()
                .filter_map(|(a, _)| *a)
                .nth(nth)
                .expect("a button");
            let command = view.world_command(action, &sim.world).expect("a command");
            sim.world.submit(command);
            sim.world.apply_pending();
        };
        assert!(sim.world.auto_judge());
        click(&mut sim, "Automatic judge: on", 0);
        assert!(!sim.world.auto_judge());
        click(&mut sim, "Automatic judge: off", 0);
        assert!(sim.world.auto_judge());
        click(&mut sim, "1st: 2 days", 0);
        click(&mut sim, "1st: 1 day", 3);
        click(&mut sim, "3rd: 10 days", 1);
        click(&mut sim, "3rd: 11 days", 2);
        assert_eq!(sim.world.jail_days(), [1, 6, 11, 19]);
    }

    #[test]
    fn the_justice_and_trade_panels_say_so_when_there_is_nothing_to_show() {
        let sim = new_sim(1, AREA);
        let justice = justice_rows(&sim.world, None);
        assert!(justice.iter().flatten().any(|(_, l)| l == "No crimes"));
        let trade = trade_rows(&sim.world);
        assert!(
            trade
                .iter()
                .flatten()
                .any(|(_, l)| l == "No caravan at the depot")
        );
        assert!(!trade.iter().flatten().any(|(a, _)| a.is_some()));
    }

    #[test]
    fn the_trade_buttons_send_their_commands_and_the_ban_toggle_flips() {
        let sim = new_sim(1, AREA);
        let view = test_view();
        let wood = sim::material::WOOD;
        for (side, add) in [
            (sim::TradeSide::Ask, true),
            (sim::TradeSide::Give, true),
            (sim::TradeSide::Ask, false),
        ] {
            assert_eq!(
                view.world_command(Action::TradeLot(side, wood, add), &sim.world),
                Some(Command::TradeLot {
                    side,
                    material: wood,
                    add
                })
            );
        }
        assert_eq!(
            view.world_command(Action::TradeClear, &sim.world),
            Some(Command::TradeClear)
        );
        assert_eq!(
            view.world_command(Action::TradeAccept, &sim.world),
            Some(Command::TradeAccept)
        );
        assert_eq!(
            view.world_command(Action::RefuseDemand, &sim.world),
            Some(Command::RefuseDemand)
        );
        assert_eq!(
            view.world_command(Action::ToggleBans, &sim.world),
            Some(Command::AllowBans {
                on: !sim.world.allows_bans()
            })
        );
    }
    #[test]
    fn a_post_demand_is_shown_with_a_refuse_button_that_sends_its_command() {
        let mut sim = new_sim(1, AREA);
        let post = sim::Post::Sheriff;
        let ask = sim::Ask::Room {
            kind: sim::ZoneKind::Jail,
            tiles: 4,
        };
        sim.world.post_demand_for_tests(post, ask);
        let vacant: Vec<_> = post_rows(&sim.world, None).into_iter().flatten().collect();
        let refuse = Action::RefusePostDemand(post);
        assert!(vacant.iter().all(|(a, _)| *a != Some(refuse)));
        assert!(
            vacant
                .iter()
                .any(|(_, l)| l.contains("waiting for a sheriff"))
        );
        let citizen = sim.world.citizens().iter().next().expect("one").0;
        sim.world.submit(Command::Appoint { post, citizen });
        sim.world.apply_pending();
        let rows: Vec<_> = post_rows(&sim.world, None).into_iter().flatten().collect();
        assert!(
            rows.iter()
                .any(|(_, l)| l.contains("The Sheriff demands a jail of 4 tiles"))
        );
        assert!(rows.iter().any(|(a, _)| *a == Some(refuse)));
        assert_eq!(
            test_view().world_command(refuse, &sim.world),
            Some(Command::RefusePostDemand { post })
        );
    }
    #[test]
    fn a_capital_names_the_rooms_its_monarch_waits_for() {
        let mut sim = new_sim(1, AREA);
        let atlas = sim::Atlas::generate(3, sim::ATLAS_SIZES[0]);
        let site = (0..atlas.size * atlas.size)
            .map(|i| (i % atlas.size, i / atlas.size))
            .find(|&(x, y)| {
                atlas.can_settle(x, y) && sim::WorldMap::new(&atlas, (x, y)).days_away[0].is_some()
            })
            .expect("a site a town can reach");
        sim.world.set_world_map(sim::WorldMap::new(&atlas, site));
        sim.world.set_rank_for_tests(sim::Rank::Capital);
        let rows: Vec<_> = post_rows(&sim.world, None).into_iter().flatten().collect();
        let wanted = "The monarch will not come without: a throne room with a chair";
        assert!(rows.iter().any(|(_, l)| l.contains(wanted)), "{rows:?}");
    }
    #[test]
    fn the_storyteller_is_reached_by_the_menu_and_its_rows_change_the_world() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Storyteller))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Storyteller));
        assert_eq!(view.panel, Some(Panel::Storyteller));
        let rows = storyteller_rows(&sim.world);
        let cells: Vec<Action> = rows.iter().flatten().filter_map(|c| c.0).collect();
        assert!(cells.contains(&Action::CycleDifficulty));
        assert!(cells.contains(&Action::TogglePauseThreats));
        let before = sim.world.difficulty();
        dispatch(&mut view, &mut sim, Action::CycleDifficulty);
        sim.world.apply_pending();
        assert_eq!(sim.world.difficulty(), before.next());
        assert!(!sim.world.threats_paused());
        dispatch(&mut view, &mut sim, Action::TogglePauseThreats);
        sim.world.apply_pending();
        assert!(sim.world.threats_paused());
        dispatch(&mut view, &mut sim, Action::TogglePauseThreats);
        sim.world.apply_pending();
        assert!(!sim.world.threats_paused());
    }

    #[test]
    fn the_alert_rows_raise_set_the_level_and_the_auto_switch() {
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let mut view = test_view();
        let level = sim.world.alert().level;
        dispatch(&mut view, &mut sim, Action::CycleAlertLevel);
        sim.world.apply_pending();
        assert_eq!(sim.world.alert().level, level.next());
        let auto = sim.world.alert().auto;
        dispatch(&mut view, &mut sim, Action::ToggleAlertAuto);
        sim.world.apply_pending();
        assert_eq!(sim.world.alert().auto, !auto);
        let cells: Vec<Action> = alert_rows(&sim.world)
            .iter()
            .flatten()
            .filter_map(|c| c.0)
            .collect();
        for want in [
            Action::ToggleAlert,
            Action::CycleAlertLevel,
            Action::ToggleAlertAuto,
        ] {
            assert!(cells.contains(&want), "{want:?} is a button");
        }
    }

    #[test]
    fn the_missions_panel_is_reached_by_clicking_and_its_picks_stick() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Missions))
        );
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Missions));
        assert_eq!(view.panel, Some(Panel::Missions));
        for kind in [sim::MissionKind::Tribute, sim::MissionKind::Raid] {
            dispatch(
                &mut view,
                &mut sim,
                Action::Mission(missions::Pick::Kind(kind)),
            );
            assert!(view.mission.is_picked(missions::Pick::Kind(kind)));
        }
        let cells: Vec<Action> = missions::rows(&sim.world, &view.mission)
            .iter()
            .flatten()
            .filter_map(|c| c.0)
            .collect();
        assert!(
            !cells.contains(&Action::Mission(missions::Pick::Send)),
            "no squad, nothing to send"
        );
    }

    /// A colony with a gifted citizen who knows at least one spell.
    fn caster_sim() -> (Sim, sim::CitizenId) {
        for seed in 1..40 {
            let sim = world_sim_seeded(seed);
            let found = sim
                .world
                .citizens()
                .iter()
                .find(|(id, c)| sim.world.has_aptitude(*id) && !c.spells.list().is_empty())
                .map(|(id, _)| id);
            if let Some(id) = found {
                return (sim, id);
            }
        }
        panic!("no gifted citizen in forty seeds");
    }

    #[test]
    fn the_spells_panel_is_a_bar_button_and_its_cast_buttons_cast() {
        assert!(
            bar_buttons()
                .iter()
                .any(|b| b.0 == Action::Panel(Panel::Spells))
        );
        let (mut sim, id) = caster_sim();
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Spells));
        assert_eq!(view.panel, Some(Panel::Spells));
        let rows = spells::rows(&sim.world);
        let spell = sim.world.citizens().get(id).unwrap().spells.list()[0];
        let casts: Vec<Action> = rows.iter().flatten().filter_map(|c| c.0).collect();
        let castable = sim.world.spell_blocks(id, spell).is_empty();
        assert_eq!(
            casts.contains(&Action::Spells(spells::Click::Cast(id, spell))),
            castable,
            "only a castable spell is a button"
        );
        assert_eq!(
            view.world_command(Action::Spells(spells::Click::Cast(id, spell)), &sim.world),
            Some(Command::Cast { citizen: id, spell })
        );
        let name = spells::spell_name(spell);
        let line = shown_lines(&sim, &view, Panel::Spells);
        assert!(
            line.iter().any(|l| l.1.contains(name)),
            "the spell is listed by name"
        );
    }

    #[test]
    fn a_blocked_spell_has_no_cast_button_and_says_why() {
        let (mut sim, id) = caster_sim();
        let spell = sim.world.citizens().get(id).unwrap().spells.list()[0];
        sim.world.submit(Command::Cast { citizen: id, spell });
        sim.world.apply_pending();
        let rows = spells::rows(&sim.world);
        let blocks = sim.world.spell_blocks(id, spell);
        let mine: Vec<_> = rows
            .iter()
            .filter(|r| r.iter().any(|c| c.1.contains(spells::spell_name(spell))))
            .collect();
        assert!(!mine.is_empty());
        for r in mine {
            let has_button = r.iter().any(|c| c.0.is_some());
            assert_eq!(has_button, blocks.is_empty());
        }
    }

    #[test]
    fn the_ring_buttons_map_to_put_on_take_off_and_the_ring_cards_answer() {
        let mut sim = world_sim();
        let view = {
            let mut v = test_view();
            v.selected = sim.world.citizens().iter().next().map(|(id, _)| id);
            v
        };
        let id = view.selected.unwrap();
        let cmd = view.world_command(Action::WearRing, &sim.world);
        assert_eq!(cmd, Some(Command::PutOnRing { citizen: id }));
        sim.world.submit(Command::PutOnRing { citizen: id });
        sim.world.apply_pending();
        if sim.world.first_star().wearer == Some(id) {
            let cmd = view.world_command(Action::WearRing, &sim.world);
            let want = if sim.world.ring_grips(id) {
                Command::ForceOffRing { citizen: id }
            } else {
                Command::TakeOffRing { citizen: id }
            };
            assert_eq!(cmd, Some(want));
        }
        for give in [true, false] {
            assert_eq!(
                view.world_command(Action::RingAnswer(give), &sim.world),
                Some(Command::AnswerRingDemand { give })
            );
        }
    }

    fn magic_row_actions(sim: &Sim, view: &View) -> Vec<Action> {
        let page = ui::inspector::page(sim, view).expect("a card");
        page.flatten()
            .iter()
            .flatten()
            .filter_map(|c| c.0)
            .collect()
    }

    #[test]
    fn the_gear_tab_wears_and_takes_off_rings_and_amulets_up_to_the_limit() {
        let mut sim = world_sim();
        let id = sim.world.citizens().iter().next().map(|(i, _)| i).unwrap();
        let at = sim.world.citizens().get(id).unwrap().pos;
        let mut view = test_view();
        view.selected = Some(id);
        view.card_tab = ui::inspector::CardTab::Gear;
        let magic = sim::Magic::from_tiers([3, 3, 3], 1);
        let rings: Vec<_> = (0..3)
            .map(|_| {
                sim.world
                    .lay_magic_for_tests(ItemKind::MagicRing, magic, at)
            })
            .collect();
        let amulet = sim.world.lay_magic_for_tests(ItemKind::Amulet, magic, at);
        let acts = magic_row_actions(&sim, &view);
        for &r in &rings {
            assert!(
                acts.contains(&Action::WearMagic(id, r)),
                "a free ring is offered"
            );
        }
        assert!(acts.contains(&Action::WearMagic(id, amulet)));
        for item in [rings[0], rings[1], amulet] {
            let cmd = view.world_command(Action::WearMagic(id, item), &sim.world);
            assert_eq!(cmd, Some(Command::WearMagic { citizen: id, item }));
            sim.world.submit(cmd.unwrap());
            sim.world.apply_pending();
        }
        assert_eq!(
            sim.world.citizens().get(id).unwrap().charms,
            [rings[0], rings[1], amulet]
        );
        let acts = magic_row_actions(&sim, &view);
        assert!(
            !acts.contains(&Action::WearMagic(id, rings[2])),
            "two rings is the limit"
        );
        assert_eq!(
            view.world_command(Action::WearMagic(id, rings[2]), &sim.world),
            None
        );
        for item in [rings[0], rings[1], amulet] {
            assert!(acts.contains(&Action::TakeOffMagic(id, item)));
        }
        let cmd = view.world_command(Action::TakeOffMagic(id, rings[0]), &sim.world);
        assert_eq!(
            cmd,
            Some(Command::RemoveMagic {
                citizen: id,
                item: rings[0]
            })
        );
        sim.world.submit(cmd.unwrap());
        sim.world.apply_pending();
        assert_eq!(sim.world.citizens().get(id).unwrap().charms.len(), 2);
        assert_eq!(
            view.world_command(Action::TakeOffMagic(id, rings[0]), &sim.world),
            None,
            "it is no longer worn"
        );
        assert!(magic_row_actions(&sim, &view).contains(&Action::WearMagic(id, rings[2])));
    }

    #[test]
    fn the_gear_tab_wears_and_takes_off_plain_jewellery_apart_from_magic() {
        let mut sim = world_sim();
        let id = sim.world.citizens().iter().next().map(|(i, _)| i).unwrap();
        let at = sim.world.citizens().get(id).unwrap().pos;
        let mut view = test_view();
        view.selected = Some(id);
        view.card_tab = ui::inspector::CardTab::Gear;
        let gold = sim::material::GOLD;
        let lay = |sim: &mut Sim, kind| sim.world.lay_item_for_tests(kind, gold, at);
        let ring = lay(&mut sim, ItemKind::PlainRing);
        let other = lay(&mut sim, ItemKind::PlainRing);
        let crown = lay(&mut sim, ItemKind::Crown);
        let acts = magic_row_actions(&sim, &view);
        assert!(acts.contains(&Action::WearJewel(id, ring)));
        assert!(
            !acts.contains(&Action::WearMagic(id, ring)),
            "no magic in it"
        );
        assert!(!acts.contains(&Action::WearJewel(id, crown)), "no noble");
        let cmd = view.world_command(Action::WearJewel(id, ring), &sim.world);
        assert_eq!(
            cmd,
            Some(Command::WearJewel {
                citizen: id,
                item: ring
            })
        );
        sim.world.submit(cmd.unwrap());
        sim.world.apply_pending();
        assert_eq!(sim.world.jewels_of(id), [ring]);
        let acts = magic_row_actions(&sim, &view);
        assert!(acts.contains(&Action::TakeOffJewel(id, ring)));
        assert!(!acts.contains(&Action::WearJewel(id, other)), "one ring");
        let cmd = view.world_command(Action::TakeOffJewel(id, ring), &sim.world);
        sim.world.submit(cmd.expect("worn"));
        sim.world.apply_pending();
        assert!(sim.world.jewels_of(id).is_empty());
        assert_eq!(
            view.world_command(Action::TakeOffJewel(id, ring), &sim.world),
            None
        );
    }

    #[test]
    fn a_things_name_says_which_gem_is_set_in_it() {
        let mut sim = world_sim();
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        let gem = sim::material::cut_of(sim::material::RUBY, 1);
        let wood = sim::material::WOOD;
        let sword = sim
            .world
            .lay_item_for_tests(ItemKind::Sword, sim::material::STEEL_BAR, at);
        let mut view = test_view();
        view.hover = Some(at);
        let bare = hud::item_text(&sim.world, sword);
        assert!(!bare.contains("set with"), "{bare}");
        sim.world.set_gem_for_tests(sword, gem, sim::Quality::Plain);
        let said = hud::item_text(&sim.world, sword);
        assert_eq!(said, format!("{bare} set with a fine cut ruby"));
        assert!(hud::hover_text(&sim, &view).contains("lain steel sword set with a fine cut ruby"));
        for piece in [Furniture::Chair, Furniture::Coffin, Furniture::Statue] {
            sim.world.put_piece_for_tests(at, piece, wood, gem);
            let text = hud::hover_text(&sim, &view);
            assert!(text.contains(") set with a fine cut ruby"), "{text}");
        }
        let ash = sim::material::ash_of(7);
        sim.world.set_gem_for_tests(sword, ash, sim::Quality::Plain);
        let said = hud::item_text(&sim.world, sword);
        assert_eq!(said, format!("{bare} set with fire demon ash"));
    }

    #[test]
    fn the_ring_card_offers_give_and_refuse_buttons() {
        let sim = world_sim();
        assert!(!hud::ring_give_label().is_empty());
        assert!(!hud::ring_refuse_label(&sim.world).is_empty());
        assert_ne!(
            hud::ring_give_label(),
            hud::ring_refuse_label(&sim.world),
            "two different choices"
        );
    }

    #[test]
    fn recover_is_a_mission_kind_button_in_the_missions_panel() {
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1))));
        let mut view = test_view();
        dispatch(&mut view, &mut sim, Action::Panel(Panel::Missions));
        let cells: Vec<(Option<Action>, String)> = missions::rows(&sim.world, &view.mission)
            .into_iter()
            .flatten()
            .collect();
        let pick = Action::Mission(missions::Pick::Kind(sim::MissionKind::Recover));
        assert!(
            cells.iter().any(|c| c.0 == Some(pick)),
            "Recover can be picked"
        );
        dispatch(&mut view, &mut sim, pick);
        assert!(
            view.mission
                .is_picked(missions::Pick::Kind(sim::MissionKind::Recover))
        );
    }

    #[test]
    fn a_workshop_queue_click_past_the_list_does_nothing() {
        let mut sim = world_sim();
        let view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        let n = WorkshopKind::Forge.recipes().len();
        let past = Action::Shop(at, ShopEdit::QueueAdd(u8::try_from(n).unwrap()));
        assert_eq!(view.world_command(past, &sim.world), None);
        let keep_past = Action::Shop(at, ShopEdit::KeepMore(u8::try_from(n).unwrap()));
        assert_eq!(view.world_command(keep_past, &sim.world), None);
        let ok = Action::Shop(at, ShopEdit::QueueAdd(0));
        assert!(matches!(
            view.world_command(ok, &sim.world),
            Some(Command::QueueAdd { recipe: 0, .. })
        ));
    }

    #[test]
    fn the_workshop_status_line_follows_orders_and_keep() {
        let mut sim = world_sim();
        let mut view = test_view();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        open_shop_page(&mut sim, &mut view, at);
        let has = |sim: &Sim, view: &View, start: &str| {
            side_lines(sim, view).iter().any(|l| l.1.contains(start))
        };
        assert!(has(&sim, &view, "Idle: no orders"));
        click_action(&mut sim, &mut view, Action::Shop(at, ShopEdit::KeepMore(0)));
        assert!(!has(&sim, &view, "Idle: no orders"));
        click_action(
            &mut sim,
            &mut view,
            Action::Shop(at, ShopEdit::KeepFewer(0)),
        );
        assert!(has(&sim, &view, "Idle: no orders"));
        click_action(&mut sim, &mut view, Action::Shop(at, ShopEdit::QueueAdd(0)));
        let waiting = side_lines(&sim, &view)
            .iter()
            .any(|l| l.1.starts_with("Waiting") || l.1.starts_with("Working"));
        assert!(waiting, "with an order the shop waits or works");
        assert!(!has(&sim, &view, "Idle: no orders"));
    }
}

#[cfg(test)]
mod gate_m3b_tests {
    use super::*;

    fn colony_sim(citizens: i32) -> Sim {
        let mut sim = Sim::running(World::new(Map::layered(2, 2, 1, 10, &mut sim::Rng::new(3))));
        sim.world.set_migration(false);
        for i in 0..citizens {
            sim.world.submit(Command::SpawnCitizen {
                at: Pos::new(8 + i, 8, 10),
            });
        }
        for m in [
            sim::material::FOOD,
            sim::material::DRINK,
            sim::material::STONE,
        ] {
            sim.world.submit(Command::AddGoods {
                at: Pos::new(8, 11, 10),
                material: m,
                amount: 400,
            });
        }
        sim.world.apply_pending();
        sim
    }

    fn view() -> View {
        let mut view = tests_view();
        view.panel = None;
        view
    }

    fn tests_view() -> View {
        crate::tests::test_view()
    }

    fn all_buttons() -> Vec<(Action, &'static str)> {
        let mut all = bar_buttons();
        all.extend(menu_buttons());
        all
    }

    #[test]
    fn every_m3b_panel_has_a_button_and_a_key() {
        for (panel, key) in [
            (Panel::Needs, KeyCode::Digit0),
            (Panel::Housing, KeyCode::Semicolon),
            (Panel::Roles, KeyCode::Digit9),
            (Panel::AutoFort, KeyCode::Quote),
        ] {
            assert!(
                all_buttons().iter().any(|b| b.0 == Action::Panel(panel)),
                "{panel:?} has no button"
            );
            assert!(
                KEYS.iter()
                    .any(|k| k.1 == key && k.2 == Action::Panel(panel)),
                "{panel:?} has no key"
            );
        }
    }

    #[test]
    fn the_panels_open_and_close_by_clicking() {
        let mut sim = colony_sim(2);
        let mut v = view();
        for panel in [Panel::Needs, Panel::Housing, Panel::Roles, Panel::AutoFort] {
            v.needs = Some(planner::Snapshot::take(&sim.world));
            dispatch(&mut v, &mut sim, Action::Panel(panel));
            assert_eq!(v.panel, Some(panel));
            assert!(side_rows(&sim, &v).len() > 1, "{panel:?} is empty");
            dispatch(&mut v, &mut sim, Action::Panel(panel));
            assert_eq!(v.panel, None);
        }
    }

    #[test]
    fn the_auto_fort_panel_controls_all_send_orders() {
        let mut sim = colony_sim(3);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::AutoFort));
        let rows = side_rows(&sim, &v);
        let preset = rows[1]
            .iter()
            .find(|c| c.1 == sim::Preset::Overseer.name())
            .and_then(|c| c.0)
            .expect("a button per preset");
        dispatch(&mut v, &mut sim, preset);
        sim.world.apply_pending();
        assert_eq!(sim.world.auto_level(sim::AutoPart::Zones), 2);
        let rows = side_rows(&sim, &v);
        let zones = rows
            .iter()
            .find(|r| r[0].1.starts_with("Zones"))
            .expect("a row per part");
        let set = zones
            .iter()
            .find(|c| c.1 == "1")
            .and_then(|c| c.0)
            .expect("a level button");
        dispatch(&mut v, &mut sim, set);
        sim.world.apply_pending();
        assert_eq!(sim.world.auto_level(sim::AutoPart::Zones), 1);
        let area = zones
            .iter()
            .find(|c| c.1 == "Set area")
            .and_then(|c| c.0)
            .unwrap();
        dispatch(&mut v, &mut sim, area);
        assert_eq!(v.tool, Tool::AutoArea);
        assert_eq!(v.auto_part, Some(sim::AutoPart::Zones));
        sim.world.submit(Command::SetAutoArea {
            part: sim::AutoPart::Zones,
            area: Some(Area::new(Pos::new(0, 0, 10), Pos::new(5, 5, 10))),
        });
        sim.world.apply_pending();
        let rows = side_rows(&sim, &v);
        let clear = rows
            .iter()
            .flatten()
            .find(|c| c.1 == "Clear area")
            .and_then(|c| c.0)
            .expect("Clear area shows once an area is set");
        dispatch(&mut v, &mut sim, clear);
        sim.world.apply_pending();
        assert!(sim.world.auto_area(sim::AutoPart::Zones).is_none());
    }

    #[test]
    fn pending_changes_accept_reject_undo_by_clicking() {
        let mut sim = colony_sim(12);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::AutoFort));
        dispatch(&mut v, &mut sim, Action::AutoPreset(sim::Preset::Overseer));
        for _ in 0..(sim::DAY_TICKS * 6) {
            sim.world.step();
        }
        assert!(
            !sim.world.auto_pending().is_empty(),
            "an Overseer colony queues changes"
        );
        let rows = side_rows(&sim, &v);
        let all: Vec<Action> = rows.iter().flatten().filter_map(|c| c.0).collect();
        assert!(all.contains(&Action::AutoAcceptAll));
        let first = sim.world.auto_pending().first().unwrap().id;
        assert!(all.contains(&Action::AutoAccept(first)));
        assert!(all.contains(&Action::AutoReject(first)));
        dispatch(&mut v, &mut sim, Action::AutoReject(first));
        sim.world.apply_pending();
        assert!(sim.world.auto_pending().iter().all(|p| p.id != first));
        dispatch(&mut v, &mut sim, Action::AutoAcceptAll);
        sim.world.apply_pending();
        assert!(sim.world.auto_pending().is_empty());
        dispatch(&mut v, &mut sim, Action::AutoPreset(sim::Preset::FullAuto));
        for _ in 0..(sim::DAY_TICKS * 6) {
            sim.world.step();
        }
        let undo = side_rows(&sim, &v)
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::AutoUndo(id)) => Some(id),
                _ => None,
            });
        if let Some(id) = undo {
            dispatch(&mut v, &mut sim, Action::AutoUndo(id));
            sim.world.apply_pending();
            assert!(sim.world.check_invariants().is_ok());
        }
    }

    #[test]
    fn fix_opens_the_needs_panel_and_accept_or_cancel_closes_the_preview() {
        let mut sim = colony_sim(12);
        let mut v = view();
        v.needs = Some(planner::Snapshot::take(&sim.world));
        dispatch(&mut v, &mut sim, Action::Panel(Panel::Needs));
        let rows = side_rows(&sim, &v);
        let fixes: Vec<alerts::FixKind> = rows
            .iter()
            .flatten()
            .filter_map(|c| match c.0 {
                Some(Action::Fix(k)) => Some(k),
                _ => None,
            })
            .collect();
        assert!(!fixes.is_empty(), "twelve citizens lack something");
        let kind = fixes[0];
        v.panel = None;
        dispatch(&mut v, &mut sim, Action::Fix(kind));
        assert_eq!(v.panel, Some(Panel::Needs));
        assert_eq!(v.fix_row, Some(kind));
        let marked = side_rows(&sim, &v)
            .iter()
            .flatten()
            .any(|c| c.1.starts_with("> "));
        assert!(marked, "the fixed row is marked");
        dispatch(&mut v, &mut sim, Action::FixCancel);
        assert!(v.fix.is_none());
        let before = sim.world.state_hash();
        dispatch(&mut v, &mut sim, Action::Fix(kind));
        assert_eq!(sim.world.state_hash(), before, "a preview changes nothing");
        if v.fix.is_some() {
            dispatch(&mut v, &mut sim, Action::FixAccept);
            assert!(v.fix.is_none());
            sim.world.apply_pending();
            assert_ne!(sim.world.state_hash(), before, "accepting sends the orders");
        }
    }

    #[test]
    fn fort_plan_buttons_map_to_place_commands_in_order() {
        let mut sim = colony_sim(12);
        let mut v = view();
        assert!(fort::enabled(&sim.world, 0));
        assert!(!fort::enabled(&sim.world, 1));
        dispatch(&mut v, &mut sim, Action::FortPhase(2));
        assert!(v.fix.is_none(), "a disabled phase previews nothing");
        assert!(v.status.as_deref().is_some_and(|s| s.contains("first")));
        dispatch(&mut v, &mut sim, Action::FortPhase(0));
        let fix = v.fix.as_ref().expect("the first phase previews");
        assert_eq!(fix.commands, vec![Command::PlaceFortPhase { phase: 0 }]);
        assert!(!fix.rooms.is_empty(), "the ghosts show");
        assert!(fort::tip(&sim, &v, 1).contains("first"));
        dispatch(&mut v, &mut sim, Action::FixAccept);
        sim.world.apply_pending();
        assert_eq!(sim.world.fort_run().placed(), 1);
        assert!(!fort::enabled(&sim.world, 0));
        assert!(
            fort::enabled(&sim.world, 1) || sim.world.fort_run().hold().is_some(),
            "the next opens once the ground is cleared"
        );
        dispatch(&mut v, &mut sim, Action::FortReset);
        sim.world.apply_pending();
        assert!(!sim.world.fort_run().is_placed());
    }

    #[test]
    fn the_sort_row_flips_by_clicking() {
        let mut sim = colony_sim(2);
        let mut v = view();
        for panel in [Panel::Citizens, Panel::Work] {
            dispatch(&mut v, &mut sim, Action::Panel(panel));
            let rows = side_rows(&sim, &v);
            let sort = rows
                .iter()
                .flatten()
                .find(|c| c.0 == Some(Action::ToggleSort))
                .unwrap_or_else(|| panic!("{panel:?} has a sort button"));
            let _ = sort;
            let was = v.attention_sort;
            dispatch(&mut v, &mut sim, Action::ToggleSort);
            assert_ne!(v.attention_sort, was);
            dispatch(&mut v, &mut sim, Action::ToggleSort);
            assert_eq!(v.attention_sort, was);
        }
    }

    #[test]
    fn the_housing_panel_edits_the_rules_by_clicking() {
        let mut sim = colony_sim(2);
        let mut v = view();
        sim.world.submit(Command::SetHousing {
            housing: sim::Housing {
                rules: vec![
                    sim::HousingRule::Seniority,
                    sim::HousingRule::Family,
                    sim::HousingRule::NearWork,
                ],
            },
        });
        sim.world.apply_pending();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::Housing));
        let before = sim.world.housing().rules.clone();
        let rows = side_rows(&sim, &v);
        let click_of = |rows: &[PanelRow], text: &str| {
            rows.iter()
                .flatten()
                .find(|c| c.1 == text)
                .and_then(|c| c.0)
        };
        let up = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(Action::Housing(homes::Click::Up(i))) => Some(i),
                _ => None,
            })
            .expect("an Up button past the first rule");
        dispatch(&mut v, &mut sim, Action::Housing(homes::Click::Up(up)));
        sim.world.apply_pending();
        let after = sim.world.housing().rules.clone();
        assert_eq!(after[up - 1], before[up]);
        assert_eq!(after[up], before[up - 1]);
        dispatch(&mut v, &mut sim, Action::Housing(homes::Click::Drop(0)));
        sim.world.apply_pending();
        assert_eq!(sim.world.housing().rules.len(), before.len() - 1);
        let rows = side_rows(&sim, &v);
        let add = rows
            .iter()
            .flatten()
            .find_map(|c| match c.0 {
                Some(a @ Action::Housing(homes::Click::Add(_))) => Some(a),
                _ => None,
            })
            .expect("a dropped rule can be added back");
        dispatch(&mut v, &mut sim, add);
        sim.world.apply_pending();
        assert_eq!(sim.world.housing().rules.len(), before.len());
        let _ = click_of;
    }

    #[test]
    fn the_roles_panel_edits_roles_by_clicking() {
        let mut sim = colony_sim(3);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::Panel(Panel::Roles));
        let n = sim.world.roles().len();
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::New));
        sim.world.apply_pending();
        assert_eq!(sim.world.roles().len(), n + 1);
        let newest = *sim.world.roles().keys().max().unwrap();
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Pick(newest)));
        assert_eq!(v.roles.role, Some(newest));
        dispatch(
            &mut v,
            &mut sim,
            Action::Roles(roles::Edit::Labor(Labors::MINING)),
        );
        sim.world.apply_pending();
        assert!(sim.world.roles()[&newest].labors.contains(Labors::MINING));
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Doctor));
        sim.world.apply_pending();
        assert!(sim.world.roles()[&newest].doctor);
        let id = sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Toggle(id)));
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Set(newest)));
        sim.world.apply_pending();
        assert!(
            sim.world
                .citizens()
                .get(id)
                .unwrap()
                .roles
                .contains(&newest)
        );
        dispatch(
            &mut v,
            &mut sim,
            Action::Roles(roles::Edit::NoHousing(true)),
        );
        sim.world.apply_pending();
        assert!(sim.world.citizens().get(id).unwrap().no_housing);
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Clear));
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Copy));
        sim.world.apply_pending();
        assert_eq!(sim.world.roles().len(), n + 2);
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::Remove));
        sim.world.apply_pending();
        assert_eq!(sim.world.roles().len(), n + 1);
        dispatch(&mut v, &mut sim, Action::Roles(roles::Edit::FreeBeds));
        sim.world.apply_pending();
        assert!(sim.world.check_invariants().is_ok());
    }

    #[test]
    fn burrow_buttons_send_orders() {
        let mut sim = colony_sim(2);
        let mut v = view();
        dispatch(&mut v, &mut sim, Action::NewBurrow);
        sim.world.apply_pending();
        let id = *sim.world.burrows().keys().next().expect("a burrow");
        dispatch(&mut v, &mut sim, Action::PickBurrow(id));
        assert_eq!(v.burrow, Some(id));
        let cid = sim.world.citizens().iter().next().unwrap().0;
        dispatch(&mut v, &mut sim, Action::CycleBurrow(cid));
        sim.world.apply_pending();
        assert_eq!(sim.world.citizens().get(cid).unwrap().burrow, Some(id));
        dispatch(&mut v, &mut sim, Action::RemoveBurrow(id));
        sim.world.apply_pending();
        assert!(sim.world.burrows().is_empty());
    }

    #[test]
    fn the_fill_and_smooth_tools_are_picked_by_clicking() {
        let all = bar_buttons();
        let _ = all;
        let mut sim = colony_sim(1);
        let mut v = view();
        for tool in [Tool::FillArea, Tool::Smooth(true), Tool::Capture] {
            let listed = CATEGORIES
                .iter()
                .any(|c| c.2.iter().any(|&(t, _)| t == tool));
            assert!(listed, "{tool:?} is in a tray");
            dispatch(&mut v, &mut sim, Action::Tool(tool));
            assert_eq!(v.tool, tool);
        }
        let on = Tool::Smooth(true);
        assert!(
            CATEGORIES
                .iter()
                .any(|c| c.2.iter().any(|&(t, _)| t == Tool::Smooth(false)))
        );
        dispatch(&mut v, &mut sim, Action::Tool(on));
        dispatch(&mut v, &mut sim, Action::Tool(Tool::Smooth(false)));
        assert_eq!(v.tool, Tool::Smooth(false));
        assert!(
            !v.shown(&sim.world, Action::FillAccept),
            "no plan, no Accept"
        );
    }
}

#[cfg(test)]
mod people_page_tests {
    use super::*;
    use crate::tests::{place_shop, test_view, world_sim};
    use crate::ui::Block;

    fn colony(citizens: i32) -> Sim {
        let mut sim = Sim::running(World::new(Map::layered(2, 2, 1, 10, &mut sim::Rng::new(3))));
        sim.world.set_migration(false);
        for i in 0..citizens {
            sim.world.submit(Command::SpawnCitizen {
                at: Pos::new(8 + i, 8, 10),
            });
        }
        sim.world.apply_pending();
        sim
    }

    fn open(sim: &Sim, panel: Panel) -> (View, Vec<PanelRow>) {
        let mut v = crate::tests::test_view();
        v.panel = Some(panel);
        let rows = side_rows(sim, &v);
        (v, rows)
    }

    fn actions(rows: &[PanelRow]) -> Vec<Action> {
        rows.iter().flatten().filter_map(|c| c.0).collect()
    }

    #[test]
    fn the_work_grid_is_a_table_with_a_column_a_labor() {
        let sim = colony(3);
        let (v, rows) = open(&sim, Panel::Work);
        assert_eq!(rows[0], vec![(None, "Work (F6)".to_string())]);
        assert_eq!(rows[1][0].0, Some(Action::ToggleSort));
        assert_eq!(rows.len(), 2 + 3);
        let page = side_page(&sim, &v);
        let Some(Block::Table(cols, _)) = page.blocks.last() else {
            panic!("the grid is a table");
        };
        assert_eq!(cols.len(), 1 + LABORS.len());
        for row in &rows[2..] {
            assert_eq!(row.len(), 1 + LABORS.len());
            assert!(matches!(row[0].0, Some(Action::SelectCitizen(_))));
        }
    }

    #[test]
    fn a_long_work_grid_repeats_its_heading() {
        let sim = colony(30);
        let v = crate::tests::test_view();
        let mut v = v;
        v.panel = Some(Panel::Work);
        let page = side_page(&sim, &v);
        let tables = page
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::Table(..)))
            .count();
        let n = sim.world.citizens().len();
        assert!(n > 12 && tables == n.div_ceil(12), "{tables} tables, {n}");
        assert!(panels::sorts_by_attention(30, v.attention_sort));
    }

    #[test]
    fn a_right_click_lowers_a_work_priority_and_a_click_raises_it() {
        let mut sim = colony(1);
        let (v, _) = open(&sim, Panel::Work);
        let page = side_page(&sim, &v);
        let Some(Block::Table(_, table)) = page.blocks.last() else {
            panic!("table");
        };
        let mining =
            &table[0].cells[1 + LABORS.iter().position(|l| l.0 == Labors::MINING).unwrap()];
        let id = sim.world.citizens().iter().next().unwrap().0;
        assert_eq!(mining.action, Some(Action::WorkCell(id, Labors::MINING)));
        assert_eq!(mining.alt, Some(Action::WorkCellLower(id, Labors::MINING)));
        let level = |sim: &Sim| {
            let c = sim.world.citizens().get(id).unwrap();
            (
                c.labors.contains(Labors::MINING),
                c.priority(Labors::MINING).level(),
            )
        };
        let mut v = v;
        sim.world.submit(Command::SetLaborPriority {
            citizen: id,
            labor: Labors::MINING,
            priority: sim::Priority::new(3),
        });
        sim.world.apply_pending();
        let mut seen = Vec::new();
        for _ in 0..4 {
            dispatch(&mut v, &mut sim, Action::WorkCellLower(id, Labors::MINING));
            sim.world.apply_pending();
            seen.push(level(&sim));
        }
        assert_eq!(seen[0], (true, 2));
        assert_eq!(seen[1], (true, 1));
        assert!(!seen[2].0, "1 lowers to off");
        assert_eq!(seen[3], (true, 7), "off lowers to the last number");
        dispatch(&mut v, &mut sim, Action::WorkCell(id, Labors::MINING));
        sim.world.apply_pending();
        assert!(!level(&sim).0, "7 raises to off");
    }

    #[test]
    fn the_burrows_page_keeps_its_rows_and_actions() {
        let mut sim = colony(2);
        sim.world.submit(Command::AddBurrow);
        sim.world.apply_pending();
        let (_, rows) = open(&sim, Panel::Burrows);
        assert_eq!(rows[0][0].1, "Burrows (F7)");
        let acts = actions(&rows);
        assert!(acts.contains(&Action::NewBurrow));
        assert!(acts.iter().any(|a| matches!(a, Action::PickShelter(_))));
        assert!(acts.iter().any(|a| matches!(a, Action::RemoveBurrow(_))));
        assert!(acts.iter().any(|a| matches!(a, Action::CycleBurrow(_))));
        assert!(rows.iter().any(|r| {
            r[0].1.starts_with("Spare beds")
                && r[1]
                    == (
                        acts.iter()
                            .copied()
                            .find(|a| matches!(a, Action::District(District::SpareDown(_)))),
                        "-".to_string(),
                    )
        }));
        assert!(rows.iter().any(|r| r[0].1.starts_with("Members ")));
    }

    #[test]
    fn the_roles_page_keeps_its_rows_and_actions() {
        let sim = colony(2);
        let (_, rows) = open(&sim, Panel::Roles);
        assert_eq!(rows[0][0].1, "Roles (9)");
        let labels: Vec<&str> = rows[1].iter().map(|c| c.1.as_str()).collect();
        assert_eq!(labels, ["New role", "Copy role", "Remove role"]);
        assert!(rows.iter().any(|r| r[0].1 == "Selected: 0"));
        let people: Vec<_> = rows.iter().filter(|r| r[0].1.starts_with("[ ] ")).collect();
        assert_eq!(people.len(), 2);
        assert!(matches!(
            people[0][0].0,
            Some(Action::Roles(roles::Edit::Toggle(_)))
        ));
    }

    #[test]
    fn the_squads_page_keeps_its_rows_and_actions() {
        let mut sim = colony(2);
        sim.world.submit(Command::AddSquad);
        sim.world.apply_pending();
        let (_, rows) = open(&sim, Panel::Squads);
        assert_eq!(rows[0][0].1, "Squads (7)");
        assert_eq!(rows[1][0].1, "New squad");
        let flat: Vec<&str> = rows.iter().flatten().map(|c| c.1.as_str()).collect();
        for want in ["Remove squad", "Equip all", "Station", "Clear order"] {
            assert!(flat.contains(&want), "{want}");
        }
        assert!(rows.iter().any(|r| r.len() == 2 && r[1].1 == "Join"));
    }

    #[test]
    fn the_housing_page_keeps_its_rows_and_actions() {
        let sim = colony(2);
        let (_, rows) = open(&sim, Panel::Housing);
        assert_eq!(rows[0][0].1, "Housing (;)");
        let acts = actions(&rows);
        assert!(
            acts.iter()
                .any(|a| matches!(a, Action::Housing(homes::Click::Add(_))))
        );
        assert!(rows.iter().any(|r| r[0].1.starts_with("Add ")));
    }

    #[test]
    fn the_spells_page_names_the_charge_first() {
        let sim = colony(2);
        let (_, rows) = open(&sim, Panel::Spells);
        assert!(rows[0][0].1.starts_with("Spells, charge "));
    }

    #[test]
    fn hover_names_the_top_thing_in_at_most_three_lines() {
        use ui::map::hover_lines;
        let mut sim = world_sim();
        let mut view = test_view();
        let (id, c) = sim.world.citizens().iter().next().unwrap();
        let (home, name) = (c.pos, hud::citizen_name(&sim.world, c));
        let doing = hud::doing(&sim.world, id, c);
        view.hover = Some(home);
        let lines = hover_lines(&sim, &view);
        assert!(lines[0].text.starts_with(&name));
        assert_eq!(lines[1].text, doing);
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        view.hover = Some(at);
        let shop = hover_lines(&sim, &view);
        let forge = piece_name(Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)));
        assert!(shop.len() == 3 && shop[0].text == forge);
        let (w, h, _) = sim.world.map().size();
        for y in 0..h {
            for x in 0..w {
                view.hover = Some(Pos::new(x, y, SURFACE));
                let n = hover_lines(&sim, &view).len();
                assert!(n <= 3, "{x},{y} gave {n} lines");
            }
        }
    }

    #[test]
    fn a_refused_placement_adds_its_reason_without_cutting_a_line() {
        let sim = world_sim();
        let tree = *sim
            .world
            .trees()
            .keys()
            .next()
            .expect("the start has trees");
        let mut view = test_view();
        view.z = tree.z;
        view.hover = Some(tree.offset(1, 0, 0));
        let plain = ui::map::hover_lines(&sim, &view);
        view.act(Action::Pick(Tool::Build(Piece::Furniture(
            Furniture::Workshop(WorkshopKind::Carpenter),
        ))));
        let refused = ui::map::hover_lines(&sim, &view);
        assert_eq!(refused.len(), plain.len() + 1);
        assert!(refused.len() <= ui::map::HOVER_LINES);
        assert!(refused.iter().zip(&plain).all(|(a, b)| a.text == b.text));
    }

    #[test]
    fn the_hover_words_are_only_about_what_the_pointer_is_on() {
        use ui::map::hover_words;
        let sim = world_sim();
        let mut view = test_view();
        view.status = Some("Autosave failed: disk full".into());
        view.hover = sim.world.citizens().iter().next().map(|(_, c)| c.pos);
        let words = hover_words(&sim, &view, None, false, true);
        assert!(!words.is_empty());
        assert!(words.iter().all(|l| !l.text.contains("Autosave")));
        assert!(hover_words(&sim, &view, None, false, false).is_empty());
        let tip = hover_words(&sim, &view, Some("Pause".into()), false, true);
        assert_eq!(tip.len(), 1);
        assert_eq!(tip[0].text, "Pause");
        let meter = hover_words(&sim, &view, None, true, true);
        assert_eq!(meter[0].text, hud::wealth_hover(&sim.world));
    }

    #[test]
    fn no_play_region_overlaps_another_or_leaves_the_window_at_any_size() {
        let windows = [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)];
        for (w, h) in windows {
            for percent in [100.0, 125.0, 150.0] {
                for dock in [60.0, 140.0, 240.0] {
                    let size = Vec2::new(w, h) / (percent / 100.0);
                    let l = Layout::compute(size, 44.0, dock);
                    let at = format!("{w}x{h} at {percent}% dock {dock}");
                    let all = l.regions();
                    assert!(l.hover.h > 0.0 && l.hover.w > 0.0, "{at}");
                    for (i, a) in all.iter().enumerate() {
                        assert!(a.x >= 0.0 && a.right() <= size.x + 0.01, "{at}: {a:?}");
                        assert!(a.y >= 0.0 && a.bottom() <= size.y + 0.01, "{at}: {a:?}");
                        for b in &all[i + 1..] {
                            assert!(!a.overlaps(b), "{at}: {a:?} overlaps {b:?}");
                        }
                    }
                    assert!(l.hover.bottom() < l.dock.y, "{at}");
                    assert!(l.column().bottom() <= l.dock.y, "{at}");
                }
            }
        }
    }

    #[test]
    fn long_tables_draw_only_the_rows_in_view() {
        use ui::render::{ROW_HEIGHT, Shown, View as ListView, sync, window};
        let mut sim = Sim::running(World::new(Map::layered(4, 4, 1, 10, &mut sim::Rng::new(1))));
        for i in 0..250 {
            sim.world.submit(Command::SpawnCitizen {
                at: Pos::new(2 + i % 16 * 3, 2 + i / 16 * 3, 10),
            });
        }
        sim.world.apply_pending();
        for panel in [Panel::Citizens, Panel::Work] {
            let mut view = test_view();
            view.panel = Some(panel);
            let lines = side_page(&sim, &view).lines();
            assert!(lines.len() >= 250, "{panel:?} has a row a citizen");
            let mut ui = bevy::ecs::world::World::new();
            let list = ui.spawn(Node::default()).id();
            let mut shown = Shown::default();
            let at = |offset: f32, ui: &mut bevy::ecs::world::World, shown: &mut Shown| {
                let mut queue = bevy::ecs::world::CommandQueue::default();
                let mut commands = Commands::new(&mut queue, &*ui);
                let list_view = ListView {
                    offset,
                    height: 400.0,
                };
                sync(
                    &mut commands,
                    list,
                    shown,
                    lines.clone(),
                    false,
                    Some(list_view),
                );
                queue.apply(ui);
                ui.get::<Children>(list).map_or(0, |c| c.len())
            };
            let top = at(0.0, &mut ui, &mut shown);
            assert!(
                top > 2 && top < 60,
                "{panel:?} draws {top} nodes at the top"
            );
            let deep = at(150.0 * ROW_HEIGHT, &mut ui, &mut shown);
            assert!(
                deep > 2 && deep < 60,
                "{panel:?} draws {deep} nodes deep in"
            );
            let (first, end) = window(
                lines.len(),
                ListView {
                    offset: 150.0 * ROW_HEIGHT,
                    height: 400.0,
                },
            );
            assert!(first > 100 && first <= 150 && end > 150, "{first}..{end}");
        }
    }

    #[test]
    fn the_offered_stamp_box_is_outlined_on_its_level_until_dismissed() {
        let sim = world_sim();
        let mut view = test_view();
        view.site_page = None;
        assert_eq!(ui::map::footprint(&sim.world, &view), None);
        let area = sim::Area::new(Pos::new(3, 4, view.z), Pos::new(8, 9, view.z));
        view.suggest.offer = Some(suggest::Offer {
            key: "bed".into(),
            name: "beds".into(),
            count: 6,
            area,
        });
        assert_eq!(
            ui::map::footprint(&sim.world, &view),
            Some((area.min(), area.max()))
        );
        view.z += 1;
        assert_eq!(ui::map::footprint(&sim.world, &view), None);
        view.z -= 1;
        view.suggest.dismiss(None);
        assert_eq!(ui::map::footprint(&sim.world, &view), None);
    }

    #[test]
    fn a_new_colony_opens_on_the_middle_of_its_founders() {
        let spots = [
            Pos::new(2, 2, 5),
            Pos::new(10, 6, 5),
            Pos::new(6, 10, 5),
            Pos::new(0, 0, 9),
        ];
        assert_eq!(
            shell_spawn::party_centre(&spots, spots[0]),
            Pos::new(6, 6, 5)
        );
    }

    #[test]
    fn name_tags_follow_the_mode() {
        use ui::map::{NameTags, TagAt, tags};
        let mut sim = world_sim();
        let mut view = test_view();
        let ids: Vec<CitizenId> = sim.world.citizens().iter().map(|(id, _)| id).collect();
        assert!(ids.len() > 1);
        view.z = sim.world.citizens().get(ids[0]).unwrap().pos.z;
        view.selected = Some(ids[0]);
        let named = |tags: &[ui::map::Tag], id: CitizenId| {
            let who = hud::citizen_name(&sim.world, sim.world.citizens().get(id).unwrap());
            tags.iter()
                .any(|t| t.at == TagAt::Citizen(id) && t.text.starts_with(&who))
        };
        let selected = tags(&sim.world, &view, NameTags::Selected);
        assert!(named(&selected, ids[0]));
        for &other in &ids[1..] {
            assert!(!named(&selected, other));
        }
        let all = tags(&sim.world, &view, NameTags::All);
        for &id in &ids {
            if sim.world.citizens().get(id).unwrap().pos.z == view.z {
                assert!(named(&all, id));
            }
        }
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        view.z = at.z;
        let bench = |t: &[ui::map::Tag]| t.iter().any(|t| t.at == TagAt::Bench(at));
        assert!(bench(&tags(&sim.world, &view, NameTags::Selected)));
        assert!(bench(&tags(&sim.world, &view, NameTags::All)));
        assert!(tags(&sim.world, &view, NameTags::Off).is_empty());
        let mut feel = feel::Feel::default();
        assert_eq!(NameTags::of(&feel), NameTags::Selected);
        feel.next_name_tags();
        assert_eq!(NameTags::of(&feel), NameTags::All);
        feel.next_name_tags();
        assert_eq!(NameTags::of(&feel), NameTags::Off);
        feel.next_name_tags();
        assert_eq!(NameTags::of(&feel), NameTags::Selected);
    }

    /// The name tags of a level with one forge, in an app running only them.
    fn tag_app() -> (App, Pos) {
        let mut sim = world_sim();
        let at = place_shop(&mut sim, WorkshopKind::Forge);
        let mut view = test_view();
        view.z = at.z;
        let ids: Vec<_> = sim.world.citizens().iter().map(|(id, _)| id).collect();
        let mut app = App::new();
        app.insert_resource(sim)
            .insert_resource(view)
            .add_systems(Update, ui::map::name_tags);
        for (i, id) in ids.into_iter().enumerate() {
            let at = Transform::from_xyz(i as f32 * 40.0, 0.0, 5.0);
            app.world_mut().spawn((shell_spawn::CitizenSprite(id), at));
        }
        app.update();
        (app, at)
    }

    fn shown_tags(app: &mut App) -> Vec<(Entity, String, Transform)> {
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Text2d, &Transform, &Visibility), With<ui::map::MapTag>>();
        q.iter(app.world())
            .filter(|(.., v)| **v != Visibility::Hidden)
            .map(|(e, text, at, _)| (e, text.0.clone(), *at))
            .collect()
    }

    fn all_tags(app: &mut App) -> usize {
        let mut q = app
            .world_mut()
            .query_filtered::<(), With<ui::map::MapTag>>();
        q.iter(app.world()).count()
    }

    /// A citizen nobody has selected and who shows no word of their own.
    fn untagged_citizen(app: &App) -> CitizenId {
        let (world, view) = (app.world(), app.world().resource::<View>());
        let sim = world.resource::<Sim>();
        let tagged = ui::map::tags(&sim.world, view, ui::map::NameTags::Selected);
        sim.world
            .citizens()
            .iter()
            .find(|(id, c)| {
                c.pos.z == view.z && tagged.iter().all(|t| t.at != ui::map::TagAt::Citizen(*id))
            })
            .expect("a citizen without a tag")
            .0
    }

    #[test]
    fn a_bench_name_is_left_alone_while_a_citizens_tag_comes_and_goes() {
        let (mut app, _) = tag_app();
        let forge = piece_name(Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)));
        let bench = |app: &mut App| {
            let (e, _, at) = shown_tags(app)
                .into_iter()
                .find(|(_, text, _)| text == forge)
                .expect("the forge is named");
            let tag = app.world().entity(e);
            let text = tag.get_change_ticks::<Text2d>().unwrap().changed;
            let color = tag.get_change_ticks::<TextColor>().unwrap().changed;
            (e, at, text, color)
        };
        app.update();
        let before = bench(&mut app);
        let id = untagged_citizen(&app);
        let tags = shown_tags(&mut app).len();
        for selected in [Some(id), None, Some(id)] {
            app.world_mut().resource_mut::<View>().selected = selected;
            app.update();
            assert_eq!(bench(&mut app), before, "{selected:?}");
            let shown = tags + usize::from(selected.is_some());
            assert_eq!(shown_tags(&mut app).len(), shown);
            assert_eq!(all_tags(&mut app), shown);
        }
    }

    #[test]
    fn a_bench_name_is_drawn_over_a_citizens_words() {
        let (mut app, _) = tag_app();
        let id = untagged_citizen(&app);
        app.world_mut().resource_mut::<View>().selected = Some(id);
        app.update();
        let forge = piece_name(Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)));
        let shown = shown_tags(&mut app);
        let bench = shown.iter().find(|t| t.1 == forge).unwrap().2;
        for (_, _, at) in shown.iter().filter(|t| t.1 != forge) {
            assert!(bench.translation.z > at.translation.z);
        }
    }

    #[test]
    fn a_kept_tag_takes_its_new_words_and_colour() {
        let (mut app, _) = tag_app();
        let mut q = app
            .world_mut()
            .query::<(Entity, &mut Text2d, &mut TextColor)>();
        let mut was = Vec::new();
        for (e, mut text, mut color) in q.iter_mut(app.world_mut()) {
            was.push((e, text.0.clone(), color.0));
            text.0 = "stale".to_string();
            color.0 = Color::NONE;
        }
        assert!(!was.is_empty());
        app.update();
        for (e, text, color) in was {
            assert_eq!(app.world().get::<Text2d>(e).unwrap().0, text);
            assert_eq!(app.world().get::<TextColor>(e).unwrap().0, color);
        }
    }

    /// `tag_app` with Bevy's own text layout, so tags have their real size,
    /// and one citizen selected.
    fn laid_out_app() -> (App, Pos, CitizenId) {
        let (mut app, forge) = tag_app();
        app.add_plugins((bevy::asset::AssetPlugin::default(), bevy::text::TextPlugin))
            .init_asset::<Image>()
            .init_asset::<bevy::image::TextureAtlasLayout>()
            .add_systems(PostUpdate, bevy::sprite::update_text2d_layout);
        // The layout runs only for text some camera sees sprites with.
        let mut seen = bevy::camera::visibility::VisibleEntities::default();
        seen.push(Entity::PLACEHOLDER, std::any::TypeId::of::<Sprite>());
        let computed = bevy::camera::ComputedCameraValues {
            target_info: Some(bevy::camera::RenderTargetInfo {
                physical_size: UVec2::splat(1000),
                scale_factor: 1.0,
            }),
            ..default()
        };
        app.world_mut().spawn((
            Camera {
                computed,
                ..default()
            },
            seen,
        ));
        let id = untagged_citizen(&app);
        app.world_mut().resource_mut::<View>().selected = Some(id);
        app.update();
        app.update();
        (app, forge, id)
    }

    /// Stands citizen `id`'s sprite at `at` and returns the room the forge's
    /// name and the citizen's tag then take, and where the tag would be
    /// were nothing in its way.
    fn stand(app: &mut App, id: CitizenId, at: Vec2) -> (Rect, Rect, f32) {
        let mut q = app
            .world_mut()
            .query::<(&shell_spawn::CitizenSprite, &mut Transform)>();
        for (sprite, mut tr) in q.iter_mut(app.world_mut()) {
            if sprite.0 == id {
                tr.translation = at.extend(5.0);
            }
        }
        app.update();
        let forge = piece_name(Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)));
        let mut q = app.world_mut().query::<(
            &ui::map::MapTag,
            &Text2d,
            &Transform,
            &bevy::text::TextLayoutInfo,
        )>();
        let (mut name, mut words) = (None, None);
        for (_, text, tr, layout) in q.iter(app.world()) {
            let size = layout.size * tr.scale.x;
            assert!(size.x > 0.0 && size.y > 0.0, "not laid out");
            let p = tr.translation.truncate();
            let room = Rect::new(p.x - size.x / 2.0, p.y, p.x + size.x / 2.0, p.y + size.y);
            if text.0 == forge {
                name = Some(room);
            } else if (p.x - at.x).abs() < 0.01 {
                words = Some(room);
            }
        }
        (
            name.unwrap(),
            words.expect("the citizen's tag"),
            at.y + 20.0,
        )
    }

    fn covers(a: Rect, b: Rect) -> bool {
        let both = a.intersect(b).size();
        both.x > 0.1 && both.y > 0.1
    }

    fn bench_point(app: &App, forge: Pos) -> Vec2 {
        let (world, view) = (app.world(), app.world().resource::<View>());
        iso_view::tile_world(view, world.resource::<Sim>().world.map(), forge)
    }

    #[test]
    fn a_citizens_words_at_a_bench_are_lifted_clear_of_its_name() {
        let (mut app, forge, id) = laid_out_app();
        let bench = bench_point(&app, forge);
        for zoom in [MIN_ZOOM, 1.0, 1.5, 2.0, 2.5, MAX_ZOOM] {
            app.world_mut().resource_mut::<View>().zoom = zoom;
            let far = stand(&mut app, id, bench + Vec2::new(900.0, 0.0));
            assert_eq!(far.1.min.y, far.2, "nothing in the way");
            for off in [
                (0.0, 0.0),
                (6.0, -6.0),
                (-6.0, 6.0),
                (32.0, 0.0),
                (0.0, -32.0),
                (0.0, 32.0),
            ] {
                let (name, words, free) = stand(&mut app, id, bench + Vec2::from(off));
                assert_eq!(name, far.0, "the bench's name stays");
                let unmoved = Rect::new(words.min.x, free, words.max.x, free + words.height());
                assert!(!covers(name, words), "{zoom} {off:?}: {name:?} {words:?}");
                if covers(name, unmoved) {
                    assert!((words.min.y - name.max.y).abs() < 0.1, "just clear");
                } else {
                    assert_eq!(words.min.y, free, "{zoom} {off:?}");
                }
                if off == (0.0, 0.0) {
                    assert!(covers(name, unmoved), "they would overlap at {zoom}");
                }
            }
        }
    }

    #[test]
    fn a_citizens_words_are_lifted_clear_of_two_names_one_above_the_other() {
        let (mut app, forge, id) = laid_out_app();
        let mut sim = app.world_mut().resource_mut::<Sim>();
        // Two one-tile benches, one a tile above the other.
        let pair = (-6..=6)
            .flat_map(|dx| (-6..=6).map(move |dy| forge.offset(dx, dy, 0)))
            .find_map(|at| {
                let pair = [at, at.offset(0, 1, 0)];
                for p in pair {
                    sim.world.submit(Command::PlaceFurniture {
                        area: Area::single(p),
                        furniture: Furniture::Workshop(WorkshopKind::Quern),
                    });
                }
                sim.world.apply_pending();
                let both = pair.iter().all(|p| sim.world.workshops().contains_key(p));
                both.then_some(pair)
            })
            .expect("room for two querns");
        let shops = sim.world.workshops().len();
        let [a, b] = pair.map(|p| bench_point(&app, p));
        let low = if a.y < b.y { a } else { b };
        stand(&mut app, id, low);
        let benches = [WorkshopKind::Forge, WorkshopKind::Quern]
            .map(|k| piece_name(Piece::Furniture(Furniture::Workshop(k))));
        let mut q = app
            .world_mut()
            .query::<(&Text2d, &Transform, &bevy::text::TextLayoutInfo)>();
        let (names, words): (Vec<_>, Vec<_>) = q
            .iter(app.world())
            .map(|(text, tr, layout)| {
                let (p, size) = (tr.translation.truncate(), layout.size * tr.scale.x);
                let min = p - Vec2::X * (size.x / 2.0);
                let named = benches.contains(&text.0.as_str());
                (named, p.x, Rect::from_corners(min, min + size))
            })
            .filter(|t| t.0 || (t.1 - low.x).abs() < 0.01)
            .partition(|t| t.0);
        assert_eq!((names.len(), words.len()), (shops, 1));
        for name in &names {
            assert!(!covers(name.2, words[0].2), "{:?} {:?}", name.2, words[0].2);
        }
    }

    #[test]
    fn a_tag_moves_up_and_back_once_as_a_citizen_passes_a_bench() {
        let (mut app, forge, id) = laid_out_app();
        let bench = bench_point(&app, forge);
        for zoom in [MIN_ZOOM, 1.0, MAX_ZOOM] {
            app.world_mut().resource_mut::<View>().zoom = zoom;
            for way in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                let lifted: Vec<bool> = (-300..=300)
                    .map(|i| {
                        let (name, words, free) = stand(&mut app, id, bench + way * i as f32);
                        assert!(!covers(name, words), "{zoom} {way} {i}");
                        words.min.y > free + 0.01
                    })
                    .collect();
                let turns = lifted.windows(2).filter(|w| w[0] != w[1]).count();
                assert_eq!(turns, 2, "{zoom} {way}");
                assert!(!lifted[0] && !lifted[600]);
            }
        }
    }

    #[test]
    fn a_tag_no_longer_shown_leaves_no_text_behind() {
        let (mut app, forge) = tag_app();
        app.world_mut().resource_mut::<View>().feel.name_tags = 1;
        app.update();
        let full = shown_tags(&mut app);
        assert!(full.len() > 1);
        assert_eq!(all_tags(&mut app), full.len());
        app.world_mut().resource_mut::<View>().z = forge.z + 1;
        app.update();
        assert_eq!(all_tags(&mut app), 0, "another level");
        app.world_mut().resource_mut::<View>().z = forge.z;
        app.update();
        assert_eq!(all_tags(&mut app), full.len());
        // The same colony without its forge.
        let bare = world_sim();
        app.insert_resource(bare);
        let citizens: Vec<_> = shown_tags(&mut app)
            .into_iter()
            .filter(|t| t.2.translation.z == 10.0)
            .map(|t| t.0)
            .collect();
        app.update();
        let after: Vec<_> = shown_tags(&mut app).into_iter().map(|t| t.0).collect();
        assert_eq!(
            after, citizens,
            "the forge's name goes and no other tag moves"
        );
        assert_eq!(all_tags(&mut app), citizens.len());
        app.world_mut().resource_mut::<View>().feel.name_tags = 2;
        app.update();
        assert_eq!(all_tags(&mut app), 0, "tags off");
    }

    #[test]
    fn the_level_strip_jumps_and_scrolls_to_the_current_level() {
        let mut sim = world_sim();
        let mut view = test_view();
        let top = sim.world.map().size().2;
        dispatch(&mut view, &mut sim, Action::GoLevel(3));
        assert_eq!(view.z, 3);
        dispatch(&mut view, &mut sim, Action::GoLevel(top + 50));
        assert_eq!(view.z, top - 1);
        assert!(view.active(Action::GoLevel(top - 1)));
        assert_eq!(ui::map::strip_levels(4, 1, 10), vec![3, 2, 1, 0]);
        for current in 0..top {
            let shown = ui::map::strip_levels(top, current, 6);
            assert_eq!(shown.len(), 6);
            assert!(shown.contains(&current));
            assert!(shown.windows(2).all(|w| w[0] == w[1] + 1));
        }
    }

    #[test]
    fn the_overlay_buttons_match_the_key_cycle() {
        let mut sim = world_sim();
        let mut view = test_view();
        let mut keyed = test_view();
        for o in overlay::Overlay::ALL {
            assert_eq!(keyed.overlay, o);
            dispatch(&mut view, &mut sim, Action::SetOverlay(o));
            assert_eq!(view.overlay, o);
            assert!(view.active(Action::SetOverlay(o)));
            dispatch(&mut keyed, &mut sim, Action::CycleOverlay);
        }
        assert_eq!(keyed.overlay, overlay::Overlay::Off);
        let buttons = shell_spawn::overlay_buttons();
        assert_eq!(buttons.len(), overlay::Overlay::ALL.len());
        let tools = shell_spawn::tool_buttons();
        assert!(
            tools.iter().all(|(a, _)| *a != Action::CycleOverlay),
            "the overlay row is the only overlay control in the bar"
        );
        assert_eq!(buttons[0].1, "Normal");
        assert!(overlay::legend(overlay::Overlay::Off).is_none());
        for o in &overlay::Overlay::ALL[1..] {
            assert!(overlay::legend(*o).is_some_and(|l| !l.ramp.is_empty()));
        }
    }

    #[test]
    fn hovering_an_alert_row_sets_the_ping_target() {
        let (a, b) = (Pos::new(1, 2, 3), Pos::new(4, 5, 3));
        let world = new_sim(1, AREA).world;
        let rows = [(false, Action::Goto(a)), (true, Action::Goto(b))];
        assert_eq!(ui::map::ping_of(rows, &world), Some(b));
        assert_eq!(ui::map::ping_of([(false, Action::Goto(a))], &world), None);
        assert_eq!(ui::map::ping_of([(true, Action::Undo)], &world), None);
    }
}

#[cfg(test)]
mod m10_click_tests {
    use super::*;
    use crate::tests::{test_view, world_sim};
    use crate::ui::next::{NextThing, next_thing};
    use sim::{DigKind, DigOrder};

    fn dig(area: sim::Area) -> Command {
        Command::Designate {
            area,
            order: DigOrder::new(DigKind::Floor),
        }
    }

    #[test]
    fn the_undo_button_takes_back_what_ctrl_z_does_and_is_hidden_when_there_is_nothing() {
        let mut sim = Sim::running(World::new(Map::layered(2, 2, 1, 10, &mut sim::Rng::new(3))));
        let mut view = test_view();
        assert!(!view.shown(&sim.world, Action::Undo), "nothing to undo yet");
        let area = sim::Area::new(Pos::new(2, 2, 2), Pos::new(4, 4, 2));
        let era = sim.era;
        view.undo.submit(&mut sim.world, era, dig(area), false);
        assert!(view.shown(&sim.world, Action::Undo));
        let jobs = sim.world.jobs().iter().count();
        assert!(jobs >= 9);
        dispatch(&mut view, &mut sim, Action::Undo);
        sim.world.apply_pending();
        assert!(sim.world.jobs().iter().count() <= jobs - 9);
        assert!(!view.shown(&sim.world, Action::Undo));
        dispatch(&mut view, &mut sim, Action::Undo);
        assert!(view.status.is_none(), "an empty undo says nothing");
    }

    #[test]
    fn the_keys_for_undo_and_overlays_are_where_the_help_says() {
        let has = |when: When, key: KeyCode, action: Action| {
            KEYS.iter()
                .any(|b| b.0 == when && b.1 == key && b.2 == action)
        };
        assert!(has(When::Ctrl, KeyCode::KeyZ, Action::Undo));
        assert!(has(When::Always, KeyCode::Backslash, Action::CycleOverlay));
    }

    #[test]
    fn escape_closes_the_menu_then_the_hub_then_the_tool_then_the_inspector() {
        let sim = world_sim();
        let mut view = test_view();
        let id = sim.world.citizens().iter().next().unwrap().0;
        view.selected = Some(id);
        view.tool = Tool::Dig(DigKind::Floor);
        view.panel = Some(Panel::Work);
        view.menu = true;
        let mut order = Vec::new();
        while let Some(first) = view.modes().first().copied() {
            order.push(first);
            assert!(view.back());
        }
        assert_eq!(
            order,
            [
                ui::nav::Mode::Menu,
                ui::nav::Mode::Hub,
                ui::nav::Mode::Tool,
                ui::nav::Mode::Inspector
            ]
        );
        assert!(!view.back(), "nothing left, so Esc may open the menu");
    }

    #[test]
    fn the_combat_log_hangs_on_its_own_holder_not_the_alert_list() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.insert_resource(test_view());
        let list = app.world_mut().spawn((AlertList, Node::default())).id();
        let dock = app
            .world_mut()
            .spawn((ui::shell::CombatLogDock, Node::default()))
            .id();
        for open in [false, true] {
            app.world_mut().resource_mut::<View>().combat_log_open = open;
            app.world_mut()
                .entity_mut(dock)
                .despawn_related::<Children>();
            app.world_mut()
                .run_system_once(move |mut c: Commands, view: Res<View>| {
                    show_combat_log(&mut c, dock, &view, vec!["A goblin hits Ann".into()], 60.0);
                })
                .unwrap();
            let kids = app.world().get::<Children>(dock).unwrap();
            assert_eq!(kids.len(), 1, "one card on the holder");
            assert!(app.world().get::<Children>(list).is_none(), "{open}");
            let words: Vec<String> = app
                .world_mut()
                .query::<&Text>()
                .iter(app.world())
                .map(|t| t.0.clone())
                .collect();
            let verb = if open { "Hide" } else { "Show" };
            assert!(words.contains(&format!("Combat log ({verb})")), "{words:?}");
            assert_eq!(words.iter().any(|w| w.contains("hits Ann")), open);
        }
        let mut view = test_view();
        let mut sim = Sim::running(World::new(Map::layered(1, 1, 1, 10, &mut sim::Rng::new(1))));
        dispatch(&mut view, &mut sim, Action::ToggleCombatLog);
        assert!(view.combat_log_open);
        dispatch(&mut view, &mut sim, Action::ToggleCombatLog);
        assert!(!view.combat_log_open);
    }

    /// A colony asked by `n` families at once, one a town, the last of
    /// them defectors. None is from a warren, which loses no standing.
    fn asked_by(n: usize) -> Sim {
        let mut sim = world_sim();
        let map = sim.world.world_map();
        let towns = map.settlements.len() as sim::SettlementId;
        let families: Vec<sim::Party> = (0..towns)
            .filter_map(|t| {
                let town = &map.settlements[usize::from(t)];
                if map.factions[usize::from(town.faction)].is_warren() {
                    return None;
                }
                let route = map.route((town.x, town.y), map.site)?;
                let adult = *sim.world.people().adults_at(sim::Home::Town(t)).first()?;
                Some((t, adult, route))
            })
            .take(n)
            .enumerate()
            .map(|(i, (t, adult, route))| {
                let purpose = if i + 1 == n {
                    sim::Purpose::Defectors(sim::Shelter::Colony)
                } else {
                    sim::Purpose::Migrants
                };
                sim::Party::new(i as u32 + 500, purpose, vec![adult], t, route, map)
            })
            .collect();
        assert_eq!(families.len(), n);
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        for party in families {
            sim.world.ask_for_tests(party, at);
        }
        sim
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect()
    }

    fn actions(app: &mut App) -> Vec<Action> {
        app.world_mut()
            .query::<&UiButton>()
            .iter(app.world())
            .map(|b| b.0)
            .collect()
    }

    fn alert_app(sim: Sim) -> App {
        let mut app = App::new();
        app.insert_resource(test_view())
            .insert_resource(sim)
            .init_resource::<Layout>()
            .add_systems(Update, alert_list);
        app.world_mut().spawn((AlertList, Node::default()));
        app.world_mut()
            .spawn((ui::shell::CombatLogDock, Node::default()));
        app
    }

    #[test]
    fn every_alert_has_an_x_that_clears_it_and_does_not_jump_to_its_place() {
        let mut sim = new_sim(1, AREA);
        let at = Pos::new(4, 4, 3);
        sim.watch
            .note(&sim.world, &[sim::Event::FireStarted { at }]);
        let mut app = alert_app(sim);
        app.init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<scroll::OnScroll>()
            .init_resource::<NextState<Screen>>()
            .add_systems(Update, ui_buttons.after(alert_list));
        app.update();
        let alerts = {
            let sim = app.world().resource::<Sim>();
            sim.watch.stacked(&sim.world)
        };
        let marks = |app: &mut App| -> Vec<alerts::Mark> {
            let all = actions(app).into_iter();
            all.filter_map(|a| match a {
                Action::ClearAlert(mark) => Some(mark),
                _ => None,
            })
            .collect()
        };
        let wanted: Vec<_> = alerts.iter().map(|a| a.mark()).collect();
        assert_eq!(marks(&mut app), wanted, "an X each");

        let fire = alerts
            .iter()
            .find(|a| a.kind == alerts::Kind::FireStarted)
            .expect("the fire")
            .mark();
        let x = app
            .world_mut()
            .query::<(Entity, &UiButton)>()
            .iter(app.world())
            .find(|(_, b)| b.0 == Action::ClearAlert(fire))
            .map(|(e, _)| e)
            .unwrap();
        let row = app.world().get::<ChildOf>(x).unwrap().parent();
        assert_eq!(
            app.world().get::<UiButton>(row).unwrap().0,
            Action::Goto(at)
        );
        for e in [x, row] {
            app.world_mut().entity_mut(e).insert(Hovered(true));
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        let z = app.world().resource::<View>().z;
        app.update();
        let sim = app.world().resource::<Sim>();
        assert!(
            sim.watch
                .stacked(&sim.world)
                .iter()
                .all(|a| a.mark() != fire)
        );
        let view = app.world().resource::<View>();
        assert!(view.z == z && view.look_at.is_none(), "it stayed put");
    }

    #[test]
    fn one_card_asks_about_thirteen_families_and_its_list_scrolls() {
        use bevy::input::mouse::AccumulatedMouseScroll;
        let mut app = alert_app(asked_by(13));
        app.add_plugins(scroll::plugin)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseScroll>();
        let mut window = Window::default();
        window.set_physical_cursor_position(Some(bevy::math::DVec2::new(300.0, 195.0)));
        app.world_mut().spawn((window, bevy::window::PrimaryWindow));
        app.update();

        let words = texts(&mut app);
        assert!(
            words.contains(&"13 families ask to join".to_string()),
            "{words:?}"
        );
        assert!(words.contains(&"Accept all".to_string()));
        let asked = words.iter().filter(|w| w.contains(" ask to join.")).count();
        assert_eq!(asked, 13, "a row each");
        let marked = words
            .iter()
            .filter(|w| w.starts_with("Defectors: "))
            .count();
        assert_eq!(marked, 1);
        let world = &app.world().resource::<Sim>().world;
        let all = hud::turn_away_all_label(world);
        let total: i32 = 12 * i32::from(sim::TURN_AWAY_STANDING);
        assert_eq!(all, format!("Turn away all (-{total} standing)"));
        assert!(words.contains(&all));
        assert!(
            words.contains(&"Turn away".to_string()),
            "defectors cost nothing"
        );
        assert!(words.iter().all(|w| w.is_ascii()));
        let buttons = actions(&mut app);
        for accept in [true, false] {
            assert!(buttons.contains(&Action::AnswerAll(accept)));
            for id in 500..513 {
                assert!(buttons.contains(&Action::Answer(id, accept)), "{id}");
            }
        }

        let (viewport, height) = app
            .world_mut()
            .query_filtered::<(Entity, &Node), With<scroll::Scroll>>()
            .single(app.world())
            .map(|(e, n)| (e, n.max_height))
            .unwrap();
        let room = app.world().resource::<Layout>().alerts.h;
        assert!(
            matches!(height, Val::Px(h) if h > 0.0 && h < room),
            "{height:?}"
        );
        assert_eq!(app.world().get::<Children>(viewport).unwrap().len(), 13);
        // Layout needs a renderer, so say what it would: a box 100 tall
        // holding 400, and the track beside it.
        let node = bevy::ui::ComputedNode {
            size: Vec2::new(12.0, 100.0),
            content_size: Vec2::new(12.0, 400.0),
            inverse_scale_factor: 1.0,
            ..default()
        };
        let wrapper = app.world().get::<ChildOf>(viewport).unwrap().parent();
        let track = app.world().get::<Children>(wrapper).unwrap()[1];
        app.world_mut().entity_mut(viewport).insert(node);
        app.world_mut().entity_mut(track).insert((
            node,
            bevy::ui::UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                300.0, 150.0,
            ))),
            bevy::picking::hover::Hovered(true),
        ));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        let offset = |app: &App| app.world().get::<ScrollPosition>(viewport).unwrap().0.y;
        assert_eq!(offset(&app), 100.0, "a click below the thumb pages down");
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();

        // Answering one family keeps the list where it was.
        let mut view = test_view();
        let before = app.world().resource::<Sim>().world.citizens().len();
        dispatch(
            &mut view,
            &mut app.world_mut().resource_mut::<Sim>(),
            Action::Answer(500, true),
        );
        app.world_mut().resource_mut::<Sim>().world.apply_pending();
        app.update();
        assert_eq!(app.world().get::<Children>(viewport).unwrap().len(), 12);
        assert_eq!(offset(&app), 100.0);
        let world = &app.world().resource::<Sim>().world;
        assert_eq!(world.citizens().len(), before + 1);

        dispatch(
            &mut view,
            &mut app.world_mut().resource_mut::<Sim>(),
            Action::AnswerAll(true),
        );
        app.world_mut().resource_mut::<Sim>().world.apply_pending();
        app.update();
        let world = &app.world().resource::<Sim>().world;
        assert_eq!(world.citizens().len(), before + 13);
        assert!(!texts(&mut app).iter().any(|w| w.contains("ask to join")));
        assert!(!actions(&mut app).contains(&Action::AnswerAll(true)));
    }

    #[test]
    fn nobody_waiting_means_no_card_and_one_family_still_has_one() {
        let mut app = alert_app(world_sim());
        app.update();
        assert!(!actions(&mut app).contains(&Action::AnswerAll(true)));
        let mut app = alert_app(asked_by(1));
        app.update();
        app.update();
        assert!(texts(&mut app).contains(&"1 family asks to join".to_string()));
        let mut view = test_view();
        dispatch(
            &mut view,
            &mut app.world_mut().resource_mut::<Sim>(),
            Action::AnswerAll(false),
        );
        app.world_mut().resource_mut::<Sim>().world.apply_pending();
        app.update();
        assert!(!actions(&mut app).contains(&Action::AnswerAll(false)));
    }

    /// Adds a guest of the tavern who asks to stay for good, as party 900.
    fn guest_asks_to_stay(sim: &mut Sim) {
        let map = sim.world.world_map();
        let (t, adult, route) = (0..map.settlements.len() as sim::SettlementId)
            .rev()
            .find_map(|t| {
                let town = &map.settlements[usize::from(t)];
                if map.factions[usize::from(town.faction)].is_warren() {
                    return None;
                }
                let route = map.route((town.x, town.y), map.site)?;
                let adult = *sim.world.people().adults_at(sim::Home::Town(t)).last()?;
                Some((t, adult, route))
            })
            .expect("a town to visit from");
        let party = sim::Party::new(900, sim::Purpose::Migrants, vec![adult], t, route, map);
        let at = sim.world.citizens().iter().next().unwrap().1.pos;
        sim.world.ask_to_stay_for_tests(party, at);
    }

    #[test]
    fn a_guest_who_would_stay_has_a_card_apart_from_the_join_card() {
        let guest_line = ", a guest at the tavern, asks to stay for good.";
        for families in [0, 2] {
            let mut sim = if families == 0 {
                world_sim()
            } else {
                asked_by(families)
            };
            guest_asks_to_stay(&mut sim);
            let world = &sim.world;
            let guest = world.petitions().last().unwrap();
            let text = hud::petition_text(world, guest);
            let no = hud::turn_away_label(world, guest);
            assert!(text.contains(guest_line), "{text}");
            assert!(text.ends_with(" They leave in 5 days."), "{text}");
            assert!(no.starts_with("Turn away (-"), "{no}");
            assert_eq!(hud::joiners(world).count(), families);
            let mut app = alert_app(sim);
            app.update();
            app.update();

            let words = texts(&mut app);
            assert_eq!(words.iter().filter(|w| **w == text).count(), 1);
            assert!(words.contains(&no));
            let buttons = actions(&mut app);
            for accept in [true, false] {
                let own = Action::Answer(900, accept);
                assert_eq!(buttons.iter().filter(|a| **a == own).count(), 1);
                assert_eq!(buttons.contains(&Action::AnswerAll(accept)), families > 0);
            }
            let title = "2 families ask to join".to_string();
            assert_eq!(words.contains(&title), families > 0);
            if families == 0 {
                assert!(!words.iter().any(|w| w.contains("to join")));
                continue;
            }
            // Turning every family away costs the one that is not a
            // defector, and leaves the guest's question up.
            let all = format!("Turn away all (-{} standing)", sim::TURN_AWAY_STANDING);
            assert!(words.contains(&all), "{words:?}");
            dispatch(
                &mut test_view(),
                &mut app.world_mut().resource_mut::<Sim>(),
                Action::AnswerAll(false),
            );
            app.world_mut().resource_mut::<Sim>().world.apply_pending();
            app.update();
            assert!(!actions(&mut app).contains(&Action::AnswerAll(false)));
            assert!(actions(&mut app).contains(&Action::Answer(900, true)));
            assert!(texts(&mut app).contains(&text));
        }
    }

    #[test]
    fn the_combat_log_has_its_own_corner_clear_of_the_alert_column() {
        for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0)] {
            for dock in [60.0, 140.0, 240.0] {
                let l = Layout::compute(Vec2::new(w, h), 44.0, dock);
                let at = format!("{w}x{h} dock {dock}");
                assert!(l.log.h > 0.0 && l.log.w > 0.0, "{at}");
                assert!(!l.log.overlaps(&l.column()), "{at}");
                assert!(!l.log.overlaps(&l.hub) && !l.log.overlaps(&l.hover), "{at}");
                assert!(
                    l.hub.bottom() <= l.log.y && l.log.bottom() <= l.hover.y,
                    "{at}"
                );
                assert_eq!(l.hover_room(), l.hover.bottom() - l.hub.y, "{at}");
            }
        }
    }

    #[test]
    fn the_next_thing_row_shows_the_top_unmet_need_with_a_fix_button() {
        let mut app = App::new();
        app.insert_resource(world_sim())
            .add_systems(Startup, |mut c: Commands| {
                c.spawn((NextThing, Node::default()));
            })
            .add_systems(Update, next_thing);
        app.update();
        app.update();
        let buttons: Vec<Action> = app
            .world_mut()
            .query::<&UiButton>()
            .iter(app.world())
            .map(|b| b.0)
            .collect();
        assert!(
            buttons.iter().any(|a| matches!(a, Action::Fix(_))),
            "a fresh colony has an unmet need: {buttons:?}"
        );
        let shown = app
            .world_mut()
            .query_filtered::<&Node, With<NextThing>>()
            .single(app.world())
            .unwrap()
            .display;
        assert_eq!(shown, Display::Flex);
    }
}

#[cfg(test)]
mod brewing {
    use super::*;
    use crate::tests::test_view;
    use sim::{Area, Furniture, ItemKind, PlantKind, Wait, WorkshopKind};

    /// Each bench's wait, one line, for the failure message.
    fn waits(sim: &Sim) -> String {
        let w = &sim.world;
        let barrels = w
            .items()
            .iter()
            .filter(|(_, i)| i.kind == ItemKind::Barrel)
            .count();
        let mut out = format!("tick {} barrels {barrels}:", w.tick());
        for (&at, s) in w.workshops() {
            out += &format!(
                " {:?} {:?} orders {};",
                s.kind,
                w.workshop_wait(at),
                s.orders
            );
        }
        out
    }

    /// A fitting spot for a bench near `c`, away from `avoid`.
    fn bench_spot(sim: &Sim, c: Pos, kind: WorkshopKind, avoid: &[Pos]) -> Pos {
        (-14..14)
            .flat_map(|dy| (-14..14).map(move |dx| c.offset(dx, dy, 0)))
            .find(|&p| {
                avoid
                    .iter()
                    .all(|a| (p.x - a.x).abs() + (p.y - a.y).abs() > 6)
                    && sim.world.bench_misfit(p, kind).is_none()
                    && Furniture::Workshop(kind)
                        .footprint(p)
                        .iter()
                        .all(|q| !sim.world.trees().contains_key(q))
            })
            .expect("room for a bench")
    }

    /// The standard embark with a carpenter and a brewery, wild berries and
    /// an apple tree about, and fellers marked: what a player would set up.
    fn colony() -> (Sim, Pos, Pos) {
        let mut sim = new_sim(1, 4);
        let (sx, sy, _) = sim.world.map().size();
        let c = Pos::new(sx / 2, sy / 2, SURFACE);
        let carp = bench_spot(&sim, c.offset(8, -6, 0), WorkshopKind::Carpenter, &[]);
        let brew = bench_spot(&sim, c.offset(-8, -6, 0), WorkshopKind::Brewery, &[carp]);
        for (at, kind) in [
            (carp, WorkshopKind::Carpenter),
            (brew, WorkshopKind::Brewery),
        ] {
            sim.world.submit(Command::PlaceFurniture {
                area: Area::single(at),
                furniture: Furniture::Workshop(kind),
            });
        }
        for (i, kind) in [PlantKind::Berrybush, PlantKind::Berrybush, PlantKind::Apple]
            .into_iter()
            .enumerate()
        {
            sim.world.submit(Command::PlantWild {
                at: c.offset(-4 + 2 * i as i32, 6, 0),
                kind,
                grown: true,
            });
        }
        sim.world.submit(Command::SetGather {
            area: Area::new(c.offset(-6, 5, 0), c.offset(2, 8, 0)),
            on: true,
        });
        sim.world.submit(Command::SetStockpile {
            area: Area::new(c.offset(-3, 3, 0), c.offset(0, 4, 0)),
            on: true,
        });
        sim.world.submit(Command::MarkTrees {
            area: Area::new(c.offset(-20, -20, 0), c.offset(20, 20, 0)),
            on: true,
        });
        // The embark brings no axes yet (#116 adds two): lend them.
        for i in 0..2 {
            sim.world.submit(Command::AddItem {
                at: c.offset(i, 1, 0),
                kind: ItemKind::Axe,
                material: material::METAL,
            });
        }
        sim.world.apply_pending();
        sim.world.submit(Command::QueueAdd {
            at: carp,
            recipe: CARPENTER_BARREL,
            count: 2,
        });
        sim.world.submit(Command::QueueAdd {
            at: brew,
            recipe: berry_brew(),
            count: 2,
        });
        sim.world.apply_pending();
        (sim, carp, brew)
    }

    const CARPENTER_BARREL: u8 = 3;

    /// The brewery's recipe that brews berries.
    fn berry_brew() -> u8 {
        WorkshopKind::Brewery
            .recipes()
            .iter()
            .position(|r| r.input == material::BERRIES)
            .expect("a berry recipe") as u8
    }

    #[test]
    fn a_standard_colony_with_a_carpenter_and_brewery_brews_from_wild_berries_by_the_end_of_summer()
    {
        let (mut sim, _, brew) = colony();
        let mut log = String::new();
        let mut brewed = false;
        for tick in 0..3 * sim::SEASON_TICKS {
            sim.world.step();
            if tick % 1000 == 0 {
                log += &waits(&sim);
                log += "\n";
            }
            brewed = sim.world.items().iter().any(|(_, i)| i.brew > 0);
            if brewed {
                break;
            }
        }
        assert!(brewed, "nothing brewed by the end of summer:\n{log}");
        assert_ne!(sim.world.workshop_wait(brew), Some(Wait::NoBarrel));
    }

    #[test]
    fn the_brewery_panel_says_it_waits_for_a_barrel() {
        let mut sim = new_sim(1, 4);
        let (sx, sy, _) = sim.world.map().size();
        let c = Pos::new(sx / 2, sy / 2, SURFACE);
        let at = bench_spot(&sim, c.offset(-8, -6, 0), WorkshopKind::Brewery, &[]);
        sim.world.submit(Command::PlaceFurniture {
            area: Area::single(at),
            furniture: Furniture::Workshop(WorkshopKind::Brewery),
        });
        sim.world.submit(Command::AddGoods {
            at: c.offset(0, 3, 0),
            material: material::BERRIES,
            amount: 3,
        });
        sim.world.submit(Command::QueueAdd {
            at,
            recipe: berry_brew(),
            count: 1,
        });
        sim.world.apply_pending();
        for _ in 0..600 {
            sim.world.step();
        }
        let says = |sim: &Sim| -> String {
            let rows = pages::workshop_rows(&sim.world, &test_view(), at);
            rows.iter()
                .flatten()
                .map(|l| l.1.clone())
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(says(&sim).contains("no empty barrel"), "{}", says(&sim));
        sim.world.submit(Command::QueueClear { at });
        sim.world.apply_pending();
        assert!(says(&sim).contains("Idle: no orders"));
    }
}
