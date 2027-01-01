//! What the citizen's hands can do with what the eye rests on: the left
//! button does the likeliest thing, the right one lists them all.

use super::scene::{Grid, LEVEL};
use super::slots::load_text;
use super::view::Session;
use super::walk::Eye;
use super::{bench, orders};
use crate::Sim;
use crate::hud::item_text;
use crate::names::{piece_name, product_text};
use crate::pages::title_of;
use crate::render::{goods_name, material_name};
use crate::shell_spawn::{PANEL, button_color};
use crate::tools::Tool;
use crate::ui::theme;
use crate::view::View;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use sim::{Command, Deed, DigKind, Load, Mech, Piece, Pos, Shape, World};
use std::f32::consts::TAU;

/// Tiles from the eye that the hands reach.
const ARM: f32 = 2.2;
const STEP: f32 = 0.05;
const DOT: f32 = 4.0;
const RING: f32 = 26.0;

/// The dot in the middle of the screen.
#[derive(Component)]
pub(super) struct Dot;

/// Round the dot, filling up as the work in hand goes on.
#[derive(Component)]
pub(super) struct Ring;

/// What the left button would do.
#[derive(Component)]
pub(super) struct Offer;

/// Work the left button is held down on: where, what, and the tick it was
/// last asked for.
pub(super) type Held = (Pos, Deed, u64);

#[derive(Component)]
pub(super) struct Choice(pub(super) Pos, pub(super) What);

/// A thing to do oneself, or an order for whoever gets to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum What {
    Do(Deed),
    Order(Tool),
    /// One more of a recipe for the fort to make.
    Queue(u8),
}

/// The tiles along the eye's line as far as `reach`, from the eye's own.
pub(super) fn line(
    grid: &Grid,
    eye: &Eye,
    (yaw, pitch): (f32, f32),
    reach: f32,
) -> impl Iterator<Item = Pos> + use<> {
    let from = Vec3::new(eye.x, eye.height(grid), eye.y);
    let way = Vec3::new(
        -yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    let mut last = None;
    (0..=(reach / STEP) as i32).filter_map(move |n| {
        let v = from + way * (n as f32 * STEP);
        let now = Pos::new(
            v.x.floor() as i32,
            v.z.floor() as i32,
            (v.y / LEVEL).floor() as i32,
        );
        (last.replace(now) != Some(now)).then_some(now)
    })
}

/// The first tile along the eye's line that `useful` says has something to
/// it. The tile underfoot counts only when the line ends on it.
pub(super) fn aim(
    grid: &Grid,
    eye: &Eye,
    way: (f32, f32),
    useful: impl Fn(Pos) -> bool,
) -> Option<Pos> {
    let here = eye.tile();
    let mut tiles = line(grid, eye, way, ARM);
    let mut last = tiles.next()?;
    for now in tiles {
        // Through the floor.
        if now.z < last.z && grid.walkable(last) {
            break;
        }
        if now != here && useful(now) {
            return Some(now);
        }
        let cell = grid.cell(now);
        if cell.solid() || cell.blocked {
            return None;
        }
        last = now;
    }
    (last == here && useful(here)).then_some(here)
}

pub(super) fn words(world: &World, at: Pos, deed: Deed) -> String {
    let barrier = || match world.mechanisms().get(&at) {
        Some(Mech::Hatch(_)) => "hatch",
        _ => "door",
    };
    match deed {
        Deed::Eat => match world.piles().get(&at) {
            Some(pile) => format!("Eat {}", material_name(pile.material)),
            None => "Eat".into(),
        },
        Deed::Drink => "Drink".into(),
        Deed::Sleep => "Sleep".into(),
        Deed::Pull => "Pull lever".into(),
        Deed::Lock => format!("Lock {}", barrier()),
        Deed::Unlock => format!("Unlock {}", barrier()),
        Deed::Take => {
            let item = world.item_to_take(at).and_then(|i| world.items().get(i));
            item.map_or_else(
                || "Take".into(),
                |item| format!("Take {}", item_text(world, item)),
            )
        }
        Deed::TakeLoad => match world.piles().get(&at) {
            Some(pile) => {
                let name = goods_name(world, pile.material);
                format!("Take {} {name}", world.takes_up(at))
            }
            None => "Take".into(),
        },
        Deed::TakeOne => "Take one".into(),
        Deed::EatHeld => match world.in_hand() {
            Some(Load::Goods { material, .. }) => format!("Eat {}", material_name(material)),
            _ => "Eat".into(),
        },
        Deed::DrinkHeld => "Drink".into(),
        Deed::Drop => match world.in_hand() {
            Some(load) => format!("Drop {}", load_text(world, load)),
            None => "Drop".into(),
        },
        Deed::Dig(kind) => match kind {
            DigKind::Floor => "Dig".into(),
            DigKind::Stair => "Dig stairs".into(),
            DigKind::Channel => "Dig channel".into(),
            DigKind::Ramp => "Dig ramp".into(),
            DigKind::Remove | DigKind::Deconstruct => {
                format!("Take down {}", standing(world, at))
            }
        },
        Deed::Fell => "Fell tree".into(),
        Deed::Bring => {
            let what = match world.in_hand() {
                Some(Load::Goods { material, .. }) => goods_name(world, material),
                Some(Load::Item(i)) => world
                    .items()
                    .get(i)
                    .map_or_else(String::new, |item| item_text(world, item)),
                None => String::new(),
            };
            format!("Add {what} to {}", planned(world, at))
        }
        Deed::Build => format!("Build {}", planned(world, at)),
        Deed::Make { recipe, .. } => world
            .workshop_at(at)
            .and_then(|p| {
                world.workshops()[&p]
                    .kind
                    .recipes()
                    .get(usize::from(recipe))
            })
            .map_or_else(String::new, |r| format!("Make {}", product_text(*r))),
    }
}

fn planned(world: &World, at: Pos) -> &'static str {
    world.sites().get(&at).map_or("", |s| piece_name(s.piece))
}

/// What a digger would take down at `at`.
fn standing(world: &World, at: Pos) -> &'static str {
    if let Some(&furniture) = world.furniture().get(&at) {
        return piece_name(Piece::Furniture(furniture));
    }
    if let Some(mech) = world.mechanisms().get(&at) {
        return piece_name(Piece::Mechanism(mech.kind()));
    }
    match world.map().get(at).map(sim::Tile::shape) {
        Some(Shape::Wall) => "wall",
        Some(Shape::Stair) => "stairs",
        Some(Shape::Ramp) => "ramp",
        _ => "floor",
    }
}

/// A ring filled clockwise from the top, `done` of the way.
fn ring(done: f32) -> BorderGradient {
    let (full, back) = (Color::WHITE, Color::BLACK.with_alpha(0.5));
    let turn = done.clamp(0.0, 1.0) * TAU;
    ConicGradient::new(
        UiPosition::CENTER,
        vec![
            AngularColorStop::new(full, 0.0),
            AngularColorStop::new(full, turn),
            AngularColorStop::new(back, turn),
            AngularColorStop::new(back, TAU),
        ],
    )
    .into()
}

pub(super) fn label(text: String) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(theme::Size::Body.px()),
            ..default()
        },
        TextLayout::no_wrap(),
    )
}

/// The dot, the ring and the offer under them, filling `root`.
pub(super) fn spawn(root: &mut ChildSpawnerCommands) {
    let middle = |top: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        width: Val::Percent(100.0),
        top: Val::Percent(50.0),
        margin: UiRect::top(Val::Px(top)),
        justify_content: JustifyContent::Center,
        ..default()
    };
    root.spawn(middle(-DOT / 2.0)).with_child((
        Node {
            width: Val::Px(DOT),
            height: Val::Px(DOT),
            ..default()
        },
        BackgroundColor(Color::WHITE),
        Outline::new(Val::Px(1.0), Val::Px(0.0), Color::BLACK),
        Dot,
    ));
    root.spawn(middle(-RING / 2.0)).with_child((
        Node {
            width: Val::Px(RING),
            height: Val::Px(RING),
            border: UiRect::all(Val::Px(4.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        ring(0.0),
        Visibility::Hidden,
        Ring,
    ));
    root.spawn(middle(16.0)).with_children(|row| {
        row.spawn((
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            Visibility::Hidden,
            Offer,
        ))
        .with_child(label(String::new()));
    });
}

pub(super) fn text_of(world: &World, at: Pos, what: What) -> String {
    match what {
        What::Do(deed) => words(world, at, deed),
        What::Order(tool) => format!("Order: {}", orders::label(tool)),
        What::Queue(_) => "Order".into(),
    }
}

fn list(commands: &mut Commands, world: &World, camera: Entity, choices: &[(Pos, What)]) -> Entity {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                padding: UiRect::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(PANEL),
            UiTargetCamera(camera),
        ))
        .with_children(|menu| {
            for &(at, what) in choices {
                menu.spawn((
                    Hovered::default(),
                    Node {
                        min_width: Val::Px(140.0),
                        padding: UiRect::all(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(button_color(false, false)),
                    Choice(at, what),
                ))
                .with_child(label(text_of(world, at, what)));
            }
        })
        .id()
}

/// Runs before the controls, which let go of the pointer on the same click
/// that opens the list, and take it back on the one that closes it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn hands(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    mut sim: ResMut<Sim>,
    mut view: ResMut<View>,
    session: Option<ResMut<Session>>,
    mut choices: Query<(&Hovered, &Choice, &mut BackgroundColor)>,
    mut offers: Query<(&mut Visibility, &Children), (With<Offer>, Without<Dot>)>,
    mut dots: Query<&mut Visibility, (With<Dot>, Without<Ring>)>,
    mut rings: Query<(&mut Visibility, &mut BorderGradient), (With<Ring>, Without<Offer>)>,
    mut texts: Query<&mut Text>,
) {
    let Some(mut session) = session else {
        return;
    };
    let session = &mut *session;
    let clicked = mouse.just_pressed(MouseButton::Left);
    for (hovered, choice, mut color) in &mut choices {
        if clicked && hovered.get() {
            let at = choice.0;
            match choice.1 {
                What::Do(deed) => sim.world.submit(Command::Do { at, deed }),
                What::Order(tool) => orders::give(&mut view, &mut sim, tool, (at, at)),
                What::Queue(recipe) => {
                    sim.world.submit(Command::QueueAdd {
                        at,
                        recipe,
                        count: 1,
                    });
                }
            }
        }
        color.set_if_neq(BackgroundColor(button_color(false, hovered.get())));
    }
    let looking = session.looking() && view.first_person.is_some();
    if (looking || clicked && !session.spent)
        && let Some(menu) = session.menu.take()
    {
        commands.entity(menu).despawn();
    }

    if session.held.is_some() && !(looking && mouse.pressed(MouseButton::Left)) {
        session.held = None;
        sim.world.submit(Command::LetGo);
    }

    let world = &sim.world;
    let order = orders::in_hand(&view).filter(|_| looking);
    let idle = looking && order.is_none() && !session.spent;
    let way = (session.yaw, session.pitch);
    let of_place = |p: Pos, d: Deed| !of_hand(d) && (d != Deed::Sleep || bed(world, p));
    let target = idle
        .then(|| {
            aim(&session.grid, &session.eye, way, |p| {
                world.first_deed(p).is_some_and(|d| of_place(p, d))
            })
        })
        .flatten();
    let under = world.citizens().get(session.who).map(|c| c.pos);
    let first = target.and_then(|at| Some((at, world.first_deed(at)?)));
    let bench = idle
        .then(|| {
            let near = |p| world.bench_near(p).is_some();
            let at = aim(&session.grid, &session.eye, way, near)?;
            world.bench_near(at)
        })
        .flatten();
    let first = first.or_else(|| {
        let at = under.filter(|_| idle && bench.is_none())?;
        let held = [Deed::EatHeld, Deed::DrinkHeld];
        let deed = world.deeds(at).into_iter().find(|d| held.contains(d))?;
        Some((at, deed))
    });
    let text = first
        .map(|(at, deed)| words(world, at, deed))
        .or_else(|| Some(title_of(world.workshops()[&bench?].kind)))
        .or_else(|| Some(orders::words(order?, session.swept)));
    for (mut shown, children) in &mut offers {
        shown.set_if_neq(if text.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        for child in children {
            if let (Some(text), Ok(mut drawn)) = (&text, texts.get_mut(*child))
                && drawn.0 != *text
            {
                drawn.0.clone_from(text);
            }
        }
    }
    for mut shown in &mut dots {
        shown.set_if_neq(if looking {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let work = world.at_work();
    for (mut shown, mut gradient) in &mut rings {
        shown.set_if_neq(match work {
            Some(_) if looking => Visibility::Inherited,
            _ => Visibility::Hidden,
        });
        if let Some((.., done)) = work {
            gradient.set_if_neq(ring(done));
        }
    }
    if !idle {
        return;
    }
    let opens = clicked && first.is_none() && bench.is_some();
    if mouse.just_pressed(MouseButton::Right) || opens {
        let target = target.or_else(|| {
            aim(&session.grid, &session.eye, way, |p| {
                world.deeds(p).iter().any(|&d| of_place(p, d))
            })
        });
        let mut deeds: Vec<(Pos, Deed)> = target
            .into_iter()
            .flat_map(|at| world.deeds(at).into_iter().map(move |d| (at, d)))
            .collect();
        if let Some(under) = under {
            for deed in world.deeds(under) {
                let word = words(world, under, deed);
                if !deeds.iter().any(|&(at, d)| words(world, at, d) == word) {
                    deeds.push((under, deed));
                }
            }
        }
        let seen = orders::target(&session.grid, &session.eye, way, Tool::Select);
        let orders = seen.into_iter().flat_map(|at| {
            let fitting = orders::fitting(world, at).into_iter();
            fitting.map(move |tool| (at, What::Order(tool)))
        });
        let deeds = deeds.into_iter().map(|(at, d)| (at, What::Do(d)));
        let all: Vec<(Pos, What)> = deeds.chain(orders).collect();
        let camera = session.camera;
        if let Some(bench) = bench {
            session.menu = Some(bench::open(&mut commands, world, camera, bench, &all));
        } else if !all.is_empty() {
            session.menu = Some(list(&mut commands, world, camera, &all));
        }
        session.free |= session.menu.is_some();
        session.spent |= opens;
    } else if let Some((at, deed)) = first.filter(|(_, d)| d.is_work()) {
        let tick = world.tick();
        // Asked for again when it was broken off with the button down.
        let asked = session
            .held
            .is_some_and(|(p, d, since)| (p, d) == (at, deed) && (work.is_some() || since == tick));
        if clicked || session.held.is_some() && !asked {
            session.held = Some((at, deed, tick));
            sim.world.submit(Command::Do { at, deed });
        }
    } else if clicked {
        sim.world.submit(match first {
            Some((at, deed)) => Command::Do { at, deed },
            None => Command::LetGo,
        });
    }
}

/// Done with what is in hand, whatever the eye rests on.
fn of_hand(deed: Deed) -> bool {
    matches!(deed, Deed::EatHeld | Deed::DrinkHeld | Deed::Drop)
}

fn bed(world: &World, p: Pos) -> bool {
    world.furniture().get(&p) == Some(&sim::Furniture::Bed)
}
