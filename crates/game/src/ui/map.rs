//! What the map shows around things: the lines about the tile under the
//! pointer, name tags and state words over citizens and benches, the
//! selection ring and outline, alert pings, the level strip and the
//! legend of the open overlay.

use bevy::asset::RenderAssetUsages;
use bevy::picking::hover::Hovered;
use bevy::sprite::Anchor;

use crate::ui::shell::Rect;
use crate::*;

/// Which name tags the map shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NameTags {
    Selected,
    All,
    Off,
}

impl NameTags {
    pub(crate) fn of(feel: &feel::Feel) -> NameTags {
        match feel.name_tags {
            1 => NameTags::All,
            2 => NameTags::Off,
            _ => NameTags::Selected,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            NameTags::Selected => "Selected",
            NameTags::All => "All",
            NameTags::Off => "Off",
        }
    }
}

/// One line of the hover box; `warn` draws it amber.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Line {
    pub(crate) text: String,
    pub(crate) warn: bool,
}

fn line(text: impl Into<String>, warn: bool) -> Line {
    Line {
        text: text.into(),
        warn,
    }
}

/// The most lines the hover box shows: the three about the thing, and the
/// red reason a placement is refused.
pub(crate) const HOVER_LINES: usize = 4;

/// What the hover box says: a tip under the pointer, else the wealth
/// meter's levels, else the tile (all of its words in debug). Nothing
/// when the pointer is not on the map or a control, so no other
/// system's message is left in it.
pub(crate) fn hover_words(
    sim: &Sim,
    view: &View,
    tip: Option<String>,
    on_meter: bool,
    pointing: bool,
) -> Vec<Line> {
    if !pointing {
        Vec::new()
    } else if let Some(text) = tip {
        vec![line(text, false)]
    } else if on_meter {
        vec![line(hud::wealth_hover(&sim.world), false)]
    } else if view.debug {
        vec![line(hud::hover_text(sim, view), false)]
    } else {
        hover_lines(sim, view)
    }
}

/// Up to three lines about the top thing under the pointer: a citizen,
/// else an animal, else a building, else an item, else the tile. What it
/// is, how it is doing, one number. A refused placement adds a red line
/// after them rather than replacing one.
pub(crate) fn hover_lines(sim: &Sim, view: &View) -> Vec<Line> {
    let world = &sim.world;
    let Some(p) = view.hover else {
        return Vec::new();
    };
    let Some(tile) = world.map().get(p) else {
        return Vec::new();
    };
    let mut lines = if !tile.revealed() {
        vec![line(hud::tile_what(tile), false)]
    } else {
        citizen_lines(world, p)
            .or_else(|| creature_lines(world, p))
            .or_else(|| building_lines(world, p))
            .or_else(|| item_lines(world, p))
            .unwrap_or_else(|| tile_lines(world, p, tile))
    };
    lines.truncate(HOVER_LINES - 1);
    if let Some(why) = hud::place_reason(world, view, p) {
        lines.push(line(why, true));
    }
    lines
}

fn citizen_lines(world: &World, p: Pos) -> Option<Vec<Line>> {
    let (id, c) = world.citizens().iter().find(|(_, c)| c.pos == p)?;
    let mut name = hud::citizen_name(world, c);
    if let Some(person) = c.person {
        name += &format!(" ({})", world.people().get(person).age(world.year()));
    }
    let trouble = c.feelings.sulk > 0
        || c.skipped.is_some()
        || c.errand.is_some_and(|e| e.need != Need::Sleep);
    let third = if c.body.is_whole() {
        line(format!("Mood: {}", c.mood().words()), false)
    } else {
        line(hud::injury_words(world, c).to_lowercase(), true)
    };
    Some(vec![
        line(name, false),
        line(hud::doing(world, id, c), trouble),
        third,
    ])
}

fn creature_lines(world: &World, p: Pos) -> Option<Vec<Line>> {
    if let Some((_, a)) = world.animals().iter().find(|(_, a)| a.pos == p) {
        let name = format!(
            "{}{}",
            if a.tame() { "Tame " } else { "" },
            a.species.name()
        );
        let state = match (a.order, a.fleeing && !a.fights()) {
            (Some(AnimalOrder::Slaughter), _) => "to slaughter".to_string(),
            (Some(AnimalOrder::Tame), _) => "to tame".to_string(),
            (_, true) => "running away".to_string(),
            _ => world.animal_words(a).trim_start_matches(", ").to_string(),
        };
        let mut out = vec![line(name, false)];
        if !state.is_empty() {
            let warn = state.contains("starving") || state.contains("hungry");
            out.push(line(state, warn));
        }
        return Some(out);
    }
    if let Some((_, r)) = world.raiders().iter().find(|(_, r)| r.pos == p) {
        let band = world.bands().iter().find(|b| b.party == r.band)?;
        let town = &world.world_map().settlements[usize::from(band.from)].name;
        return Some(vec![
            line(format!("Raider of {town}"), true),
            line(band.words(), true),
        ]);
    }
    let m = world.monsters().iter().find(|m| m.pos == p)?;
    let mut out = vec![line(format!("{} ({})", m.name, m.breed.name()), true)];
    if !m.body.is_whole() {
        out.push(line(format!("harm {} of {}", m.body.harm(), m.size), false));
    }
    Some(out)
}

fn building_lines(world: &World, p: Pos) -> Option<Vec<Line>> {
    let at = world
        .workshop_at(p)
        .or_else(|| world.engine_at(p))
        .unwrap_or(p);
    let piece = *world.furniture().get(&at)?;
    let name = piece_name(Piece::Furniture(piece));
    if let Some(shop) = world.workshops().get(&at) {
        let recipe = shop.recipe();
        let product = product_text(recipe);
        return Some(vec![
            line(name, false),
            line(recipe_text(&product, recipe), false),
            line(format!("{} orders", shop.orders), false),
        ]);
    }
    let mut out = vec![line(name, false)];
    if piece.power_role().is_some() {
        let ratio = world.power_ratio(at);
        out.push(line(format!("Power {ratio}%"), ratio == 0));
    } else if piece == Furniture::Bed && world.zone_at(at).is_none() {
        out.push(line("not in a room, unused", true));
    }
    Some(out)
}

fn item_lines(world: &World, p: Pos) -> Option<Vec<Line>> {
    let items = world.items_at(p);
    if let Some(item) = items.iter().find_map(|&id| world.items().get(id)) {
        let name = match item.book {
            Some(book) => hud::book_text(world, book),
            None if item.kind == ItemKind::Ring => "The One".to_string(),
            None => format!(
                "{} {} {}",
                quality_name(item.quality),
                render::material_name(item.material),
                item_name(item.kind)
            ),
        };
        let mut out = vec![line(name, false)];
        if items.len() > 1 {
            out.push(line(format!("{} items here", items.len()), false));
        }
        return Some(out);
    }
    let pile = world.piles().get(&p).filter(|pile| pile.amount > 0)?;
    Some(vec![
        line(
            format!("{} {}", pile.amount, render::material_name(pile.material)),
            false,
        ),
        line("on the ground", false),
    ])
}

fn tile_lines(world: &World, p: Pos, tile: sim::Tile) -> Vec<Line> {
    let mut out = vec![line(hud::tile_what(tile), false)];
    if let Some((id, job)) = world.jobs().iter().find(|(_, j)| j.target == p) {
        let lost = world.unreachable_jobs().contains(&id);
        out.push(line(
            if lost {
                format!("{}: no citizen can reach it", dig_name(job.kind))
            } else {
                format!("designated: {}", dig_name(job.kind))
            },
            lost,
        ));
    } else if world.magma_depth(p) > 0 {
        out.push(line("magma", true));
    } else if world.stockpile().contains(&p) {
        out.push(line("stockpile", false));
    } else if world.farms().contains_key(&p) {
        out.push(line("farm plot", false));
    } else if world.gather_zone().contains(&p) {
        out.push(line("gather zone", false));
    } else if let Some(tree) = world.tree_base_at(p).and_then(|b| world.trees().get(&b)) {
        out.push(line(if tree.grown() { "tree" } else { "sapling" }, false));
    }
    out.push(line(format!("{} C", world.temperature_at(p)), false));
    out
}

/// What a name tag sits over.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum TagAt {
    Citizen(CitizenId),
    Bench(Pos),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Tag {
    pub(crate) at: TagAt,
    pub(crate) text: String,
    pub(crate) warn: bool,
}

/// The one state word that matters for a citizen right now, if any.
pub(crate) fn state_word(world: &World, id: CitizenId, c: &sim::Citizen) -> Option<&'static str> {
    let near = |q: Pos| q.z == c.pos.z && (q.x - c.pos.x).abs().max((q.y - c.pos.y).abs()) <= 2;
    if world.raiders().iter().any(|(_, r)| near(r.pos))
        || world.monsters().iter().any(|m| near(m.pos))
    {
        return Some("fighting");
    }
    if world.asleep(id) {
        return Some("sleeping");
    }
    match c.errand.map(|e| e.need) {
        Some(Need::Hunger) => return Some("hungry"),
        Some(Need::Thirst) => return Some("thirsty"),
        _ => {}
    }
    if c.haul.is_some() {
        return Some("hauling");
    }
    hud::doing(world, id, c)
        .starts_with("Idle")
        .then_some("idle")
}

/// The tags to draw on the viewed level. Benches are named in every mode
/// but Off; citizens are named when selected (or holding the role being
/// looked at) or in All mode, and the others show only a state word.
pub(crate) fn tags(world: &World, view: &View, mode: NameTags) -> Vec<Tag> {
    if mode == NameTags::Off {
        return Vec::new();
    }
    let role = (view.panel == Some(Panel::Roles))
        .then(|| roles::current(world, view.roles.role))
        .flatten();
    let mut out = Vec::new();
    for (id, c) in world.citizens().iter().filter(|(_, c)| c.pos.z == view.z) {
        let named = mode == NameTags::All
            || view.selected == Some(id)
            || role.is_some_and(|r| c.roles.contains(&r));
        let word = state_word(world, id, c).filter(|w| named || *w != "idle");
        let text = match (named, word) {
            (true, Some(w)) => format!("{}\n{w}", hud::citizen_name(world, c)),
            (true, None) => hud::citizen_name(world, c),
            (false, Some(w)) => w.to_string(),
            (false, None) => continue,
        };
        let warn = matches!(word, Some("hungry" | "thirsty" | "fighting"));
        out.push(Tag {
            at: TagAt::Citizen(id),
            text,
            warn,
        });
    }
    for (&at, shop) in world.workshops().iter().filter(|(p, _)| p.z == view.z) {
        out.push(Tag {
            at: TagAt::Bench(at),
            text: piece_name(Piece::Furniture(Furniture::Workshop(shop.kind))).to_string(),
            warn: false,
        });
    }
    out
}

/// The corners of what the open page selects, to outline: a bench with
/// its reach, a room's area or a single machine; with no page open, the
/// box a stamp suggestion offers to save.
pub(crate) fn footprint(world: &World, view: &View) -> Option<(Pos, Pos)> {
    use hud::SitePage::*;
    if view.site_page.is_none() {
        let area = view.suggest.offer.as_ref()?.area;
        let (a, b) = (area.min(), area.max());
        return (a.z == view.z).then_some((a, b));
    }
    let one = |p: Pos| Some((p, p));
    let zone = |id| {
        let z = world.zones().get(id)?;
        Some((z.area.min(), z.area.max()))
    };
    let (a, b) = match view.site_page? {
        Workshop(at) => {
            let (hx, hy) = world.workshops().get(&at)?.kind.half_size();
            (at.offset(-hx, -hy, 0), at.offset(hx, hy, 0))
        }
        Engine(p) => {
            let big = world.engines().get(&p)?.kind == sim::EngineKind::Ballista;
            if big {
                (p.offset(-1, -1, 0), p.offset(1, 1, 0))
            } else {
                one(p)?
            }
        }
        Lever(p) | Piston(p) | Gate(p) | Sink(p) | Power(p) | Farm(p) => one(p)?,
        Bedroom(id) | Library(id) | Warehouse(id) | Zone(id) => zone(id)?,
        Book(_) => return None,
        Beast(crate::beastlore::Great::Monster(id), _) => {
            one(world.monsters().iter().find(|m| m.id == id)?.pos)?
        }
        Beast(..) => return None,
    };
    (a.z == view.z).then_some((a, b))
}

/// What a ping hovers over: the place of the alert row under the pointer,
/// where its unit is now.
pub(crate) fn ping_of(
    rows: impl IntoIterator<Item = (bool, Action)>,
    world: &sim::World,
) -> Option<Pos> {
    rows.into_iter().find_map(|(hovered, action)| match action {
        Action::Goto(at) if hovered => Some(at),
        Action::Units(units::Click::Jump(unit, was)) if hovered => {
            Some(unit.pos(world).unwrap_or(was))
        }
        _ => None,
    })
}

/// The alert place being pointed at, drawn as a pulsing ring.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ping(pub(crate) Option<Pos>);

/// The levels the strip shows, top first: all of them when they fit,
/// else the rows' worth around the current one.
pub(crate) fn strip_levels(total: i32, current: i32, rows: usize) -> Vec<i32> {
    let rows = rows.max(1) as i32;
    if total <= rows {
        return (0..total).rev().collect();
    }
    let top = (current + rows / 2).clamp(rows - 1, total - 1);
    (top - rows + 1..=top).rev().collect()
}

const ROW: f32 = 18.0;
const RING: i32 = 40;

#[derive(Component)]
pub(crate) struct ZStrip;
#[derive(Component)]
pub(crate) struct ZButton;
#[derive(Component)]
pub(crate) struct MapTag(TagAt);
#[derive(Component)]
pub(crate) struct OutlineEdge;
#[derive(Component)]
pub(crate) struct PingMarker;
#[derive(Component)]
pub(crate) struct LegendBar;
#[derive(Component)]
pub(crate) struct LegendLow;
#[derive(Component)]
pub(crate) struct LegendHigh;
#[derive(Component)]
pub(crate) struct LegendSwatches;

/// The strip at the map's left edge, empty until it is filled.
pub(crate) fn spawn_strip(commands: &mut Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..default()
        },
        GlobalZIndex(4),
        ZStrip,
    ));
}

/// The legend under the dock's bars: low word, colour ramp, high word.
pub(crate) fn spawn_legend(commands: &mut Commands) -> Entity {
    let font = || TextFont {
        font_size: FontSize::Px(14.0),
        ..default()
    };
    let swatches = commands
        .spawn((
            Node {
                column_gap: Val::Px(2.0),
                ..default()
            },
            LegendSwatches,
        ))
        .id();
    commands
        .spawn((
            Node {
                column_gap: Val::Px(8.0),
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                align_self: AlignSelf::FlexEnd,
                margin: UiRect::right(Val::Px(8.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(shell_spawn::PANEL),
            LegendBar,
        ))
        .with_child((Text::new(""), font(), LegendLow))
        .add_child(swatches)
        .with_child((Text::new(""), font(), LegendHigh))
        .id()
}

fn set<T: PartialEq>(field: &mut T, value: T) {
    if *field != value {
        *field = value;
    }
}

/// Fills the legend for the open overlay, hiding it when there is none.
#[allow(clippy::type_complexity)]
pub(crate) fn legend(
    mut commands: Commands,
    view: Res<View>,
    mut bar: Query<&mut Node, With<LegendBar>>,
    mut low: Query<&mut Text, (With<LegendLow>, Without<LegendHigh>)>,
    mut high: Query<&mut Text, (With<LegendHigh>, Without<LegendLow>)>,
    swatches: Query<Entity, With<LegendSwatches>>,
    mut shown: Local<overlay::Overlay>,
) {
    let Ok(mut node) = bar.single_mut() else {
        return;
    };
    let now = overlay::legend(view.overlay);
    set(
        &mut node.display,
        if now.is_some() {
            Display::Flex
        } else {
            Display::None
        },
    );
    if *shown == view.overlay {
        return;
    }
    *shown = view.overlay;
    let (Some(legend), Ok(mut low), Ok(mut high), Ok(swatches)) =
        (now, low.single_mut(), high.single_mut(), swatches.single())
    else {
        return;
    };
    low.0 = format!("{}: {}", view.overlay.label(), legend.low);
    high.0 = legend.high.to_string();
    commands.entity(swatches).despawn_related::<Children>();
    for [r, g, b, a] in legend.ramp {
        let swatch = commands
            .spawn((
                Node {
                    width: Val::Px(22.0),
                    height: Val::Px(14.0),
                    ..default()
                },
                BackgroundColor(Color::srgba_u8(r, g, b, a.max(90))),
            ))
            .id();
        commands.entity(swatches).add_child(swatch);
    }
}

/// Places the level strip and fills it with the levels it has room for.
#[allow(clippy::type_complexity)]
pub(crate) fn level_strip(
    mut commands: Commands,
    layout: Res<Layout>,
    sim: Res<Sim>,
    view: Res<View>,
    mut strip: Query<(Entity, &mut Node), With<ZStrip>>,
    mut buttons: Query<(&Hovered, &UiButton, &mut BackgroundColor), With<ZButton>>,
    mut shown: Local<Vec<i32>>,
) {
    let Ok((entity, mut node)) = strip.single_mut() else {
        return;
    };
    let rect: Rect = layout.strip;
    set(&mut node.left, Val::Px(rect.x));
    set(&mut node.top, Val::Px(rect.y));
    set(&mut node.width, Val::Px(rect.w));
    set(&mut node.height, Val::Px(rect.h));
    let total = sim.world.map().size().2;
    let levels = strip_levels(total, view.z, (rect.h / ROW) as usize);
    if *shown != levels {
        commands.entity(entity).despawn_related::<Children>();
        for &z in &levels {
            let button = commands
                .spawn((
                    Hovered::default(),
                    Node {
                        height: Val::Px(ROW - 2.0),
                        margin: UiRect::bottom(Val::Px(2.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(shell_spawn::button_color(false, false)),
                    UiButton(Action::GoLevel(z)),
                    ZButton,
                ))
                .with_child((
                    Text::new(z.to_string()),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextLayout::no_wrap(),
                ))
                .id();
            commands.entity(entity).add_child(button);
        }
        *shown = levels;
    }
    for (hovered, button, mut color) in &mut buttons {
        let lit = matches!(button.0, Action::GoLevel(z) if z == view.z);
        let now = BackgroundColor(shell_spawn::button_color(lit, hovered.get()));
        if *color != now {
            *color = now;
        }
    }
}

/// Which alert row the pointer is on, kept for the map to ping.
pub(crate) fn alert_ping(
    sim: Res<Sim>,
    mut ping: ResMut<Ping>,
    rows: Query<(&Hovered, &UiButton, &ChildOf)>,
    list: Query<Entity, With<AlertList>>,
) {
    let Ok(list) = list.single() else {
        return;
    };
    let now = Ping(ping_of(
        rows.iter()
            .filter(|(_, _, parent)| parent.parent() == list)
            .map(|(h, b, _)| (h.get(), b.0)),
        &sim.world,
    ));
    if *ping != now {
        *ping = now;
    }
}

/// A ring of pixels, white so a sprite can colour it.
fn ring_image() -> Image {
    let n = (RING * 2) as u32;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 + 0.5 - RING as f32).powi(2)
                + (y as f32 + 0.5 - RING as f32).powi(2))
            .sqrt();
            let edge = (d - (RING as f32 - 5.0)).abs();
            let alpha = if edge < 2.5 { 255 } else { 0 };
            data.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

const SELECT: Color = Color::srgb(1.0, 0.85, 0.3);
const PING: Color = Color::srgb(1.0, 0.4, 0.3);

/// Draws the selection ring, the footprint outline and the alert ping.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn marks(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    time: Res<Time>,
    sim: Res<Sim>,
    view: Res<View>,
    ping: Res<Ping>,
    mut ring: Local<Option<Handle<Image>>>,
    mut select: Query<
        &mut Sprite,
        (
            With<SelectMarker>,
            Without<PingMarker>,
            Without<OutlineEdge>,
        ),
    >,
    mut pings: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<PingMarker>, Without<OutlineEdge>),
    >,
    mut edges: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<OutlineEdge>, Without<PingMarker>),
    >,
) {
    let ring = ring.get_or_insert_with(|| images.add(ring_image())).clone();
    let t = TILE as f32;
    if let Ok(mut sprite) = select.single_mut() {
        if sprite.image != ring {
            sprite.image = ring.clone();
        }
        sprite.color = SELECT;
        sprite.custom_size = Some(Vec2::splat(t * 1.1));
    }
    let map = sim.world.map();

    let target = ping.0.filter(|p| p.z == view.z);
    let Some((mut transform, mut sprite, mut visibility)) = pings.iter_mut().next() else {
        commands.spawn((
            Sprite::from_image(ring.clone()),
            Transform::from_xyz(0.0, 0.0, 9.5),
            Visibility::Hidden,
            PingMarker,
        ));
        return;
    };
    match target {
        Some(p) => {
            let Vec2 { x, y } = tile_world(&view, map, p);
            let beat = (time.elapsed_secs() * 4.0).sin() * 0.5 + 0.5;
            transform.translation = Vec3::new(x, y, 9.5);
            sprite.color = PING.with_alpha(0.5 + 0.5 * (1.0 - beat));
            sprite.custom_size = Some(Vec2::splat(t * (1.4 + 0.8 * beat)));
            *visibility = Visibility::Inherited;
        }
        None => *visibility = Visibility::Hidden,
    }

    let boxed = footprint(&sim.world, &view);
    let mut slots = edges.iter_mut();
    if let Some((a, b)) = boxed {
        let thick = 3.0;
        let sides: Vec<(f32, f32, f32, f32, f32)> = if view.iso {
            let c = iso_view::corners(&view, map, a, b);
            (0..4)
                .map(|i| {
                    let ((x, y), angle, len) =
                        ui::links::segment((c[i].x, c[i].y), (c[(i + 1) % 4].x, c[(i + 1) % 4].y));
                    (x, y, len + thick, thick, angle)
                })
                .collect()
        } else {
            let size = map.size();
            let (x0, y0) = render::tile_center(size, a.x, a.y);
            let (x1, y1) = render::tile_center(size, b.x, b.y);
            let (w, h) = ((x1 - x0).abs() + t, (y0 - y1).abs() + t);
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            vec![
                (cx, cy + h / 2.0, w, thick, 0.0),
                (cx, cy - h / 2.0, w, thick, 0.0),
                (cx - w / 2.0, cy, thick, h, 0.0),
                (cx + w / 2.0, cy, thick, h, 0.0),
            ]
        };
        for (x, y, sw, sh, angle) in sides {
            let at = Transform::from_xyz(x, y, 8.0).with_rotation(Quat::from_rotation_z(angle));
            if let Some((mut tr, mut sp, mut vis)) = slots.next() {
                *tr = at;
                sp.custom_size = Some(Vec2::new(sw, sh));
                *vis = Visibility::Inherited;
            } else {
                commands.spawn((
                    Sprite::from_color(SELECT, Vec2::new(sw, sh)),
                    at,
                    OutlineEdge,
                ));
            }
        }
    }
    for (_, _, mut vis) in slots {
        *vis = Visibility::Hidden;
    }
}

/// How much a map tag is scaled at camera scale `zoom`: zoomed out up to
/// [`TAG_KEEP_SIZE`] it grows with the camera so it keeps its on-screen
/// size; zoomed in it is never drawn smaller than its font.
fn tag_scale(zoom: f32) -> f32 {
    zoom.clamp(1.0, TAG_KEEP_SIZE)
}

/// The camera scale past which map tags shrink again, so a far view is
/// not covered in words.
const TAG_KEEP_SIZE: f32 = 2.5;

/// The width and height of a tag's words at scale 1, as laid out in the
/// default monospace font: 7.8 px a letter and 16 a line, at 13 px.
fn tag_box(text: &str) -> Vec2 {
    let wide = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    Vec2::new(
        (wide as f32 * 7.8).ceil(),
        text.lines().count() as f32 * 16.0,
    )
}

/// Puts the name tags over citizens and benches. Each keeps its own text
/// entity while shown.
#[allow(clippy::type_complexity)]
pub(crate) fn name_tags(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    citizens: Query<(&CitizenSprite, &Transform), Without<MapTag>>,
    mut shown: Query<(Entity, &MapTag, &mut Transform, &mut Text2d, &mut TextColor)>,
) {
    let world = &sim.world;
    let mode = NameTags::of(&view.feel);
    let drawn: BTreeMap<CitizenId, Vec3> = citizens
        .iter()
        .map(|(id, tr)| (id.0, tr.translation))
        .collect();
    let tag_size = tag_scale(view.zoom);
    let mut old: HashMap<TagAt, Entity> = shown.iter().map(|(e, tag, ..)| (tag.0, e)).collect();
    let tags = tags(world, &view, mode);
    let bench_at = |p| tile_world(&view, world.map(), p) + Vec2::Y * (TILE as f32 * 0.7);
    // Where each bench's name is and how much room it takes, lowest first
    // so a citizen's words lifted off one are checked against the next.
    let mut benches: Vec<(Vec2, Vec2)> = tags
        .iter()
        .filter_map(|tag| match tag.at {
            TagAt::Bench(p) => Some((bench_at(p), tag_box(&tag.text) * tag_size)),
            TagAt::Citizen(_) => None,
        })
        .collect();
    benches.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    for tag in tags {
        // Where a bench's name and a citizen's words overlap, the name is on top.
        let (x, y, z) = match tag.at {
            TagAt::Citizen(id) => {
                let Some(v) = drawn.get(&id) else {
                    continue;
                };
                let size = tag_box(&tag.text) * tag_size;
                let mut y = v.y + 20.0;
                for (name, room) in &benches {
                    let across = (v.x - name.x).abs() < (size.x + room.x) / 2.0;
                    if across && y < name.y + room.y && name.y < y + size.y {
                        y = name.y + room.y;
                    }
                }
                (v.x, y, 10.0)
            }
            TagAt::Bench(p) => {
                let at = bench_at(p);
                (at.x, at.y, 10.1)
            }
        };
        let at = Transform::from_xyz(x, y, z).with_scale(Vec3::splat(tag_size));
        let color = TextColor(if tag.warn {
            ui::theme::WARN
        } else {
            ui::theme::TEXT
        });
        if let Some(entity) = old.remove(&tag.at)
            && let Ok((_, _, mut tr, mut text, mut tc)) = shown.get_mut(entity)
        {
            *tr = at;
            if text.0 != tag.text {
                text.0 = tag.text;
            }
            if *tc != color {
                *tc = color;
            }
        } else {
            commands.spawn((
                Text2d::new(tag.text),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                color,
                Anchor::BOTTOM_CENTER,
                at,
                MapTag(tag.at),
            ));
        }
    }
    for entity in old.into_values() {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_keeps_its_screen_size_zoomed_out_then_shrinks_and_never_drops_below_its_font() {
        for zoom in [1.0, 1.5, 2.0, 2.5] {
            assert_eq!(tag_scale(zoom) / zoom, 1.0, "zoom {zoom}");
        }
        assert!(tag_scale(4.0) / 4.0 < 1.0);
        assert_eq!(tag_scale(0.5), 1.0);
    }
}
