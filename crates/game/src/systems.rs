//! The in-play systems: input, the sim clock, drawing, the HUD and the side panel.

use super::*;
use crate::land::Lands;
use crate::people_art::{self, PeopleArt};
use crate::water_draw::{Pool, Pools, Under};

/// Wheel notches in one frame's scroll. A mouse wheel reports lines (one
/// per notch); a macOS trackpad reports pixels, many per frame.
pub(crate) fn scroll_notches(delta: f32, unit: MouseScrollUnit, pixels_per_notch: f32) -> f32 {
    let notches = match unit {
        MouseScrollUnit::Line => delta,
        MouseScrollUnit::Pixel => delta / pixels_per_notch,
    };
    notches.clamp(-MAX_NOTCHES_PER_FRAME, MAX_NOTCHES_PER_FRAME)
}

/// Notches of zoom the plus and minus keys ask for this frame. The pointer
/// is on the map, so these zoom toward it like the wheel; the buttons zoom
/// toward the middle because the pointer is on them.
pub(crate) fn zoom_key_notches(plus: bool, minus: bool) -> f32 {
    f32::from(u8::from(plus)) - f32::from(u8::from(minus))
}

/// Camera scale and position after zooming in by `notches` (out when
/// negative). `offset` is the pointer's distance from the screen centre in
/// pixels, y up; the world point under it stays under it.
pub(crate) fn zoom_step(
    scale: f32,
    centre: Vec2,
    offset: Vec2,
    notches: f32,
    step: f32,
) -> (f32, Vec2) {
    let new = (scale * step.powf(-notches)).clamp(MIN_ZOOM, MAX_ZOOM);
    (new, centre + offset * (scale - new))
}

/// Percent shown for a camera scale: 100% is one pixel per pixel.
pub(crate) fn zoom_percent(scale: f32) -> f32 {
    100.0 / scale
}

/// Tiles on the straight line from `a` to `b` on `b`'s level, both ends
/// included, so a fast brush stroke leaves no gaps.
pub(crate) fn line(a: Pos, b: Pos) -> Vec<Pos> {
    let steps = (b.x - a.x).abs().max((b.y - a.y).abs());
    (0..=steps)
        .map(|i| {
            let t = if steps == 0 {
                0.0
            } else {
                i as f32 / steps as f32
            };
            let lerp = |from: i32, to: i32| from + ((to - from) as f32 * t).round() as i32;
            Pos::new(lerp(a.x, b.x), lerp(a.y, b.y), b.z)
        })
        .collect()
}

/// A typed level, clamped onto the map.
pub(crate) fn parse_level(typed: &str, levels: i32) -> Option<i32> {
    typed
        .trim()
        .parse::<i32>()
        .ok()
        .map(|z| z.clamp(0, levels - 1))
}

/// A typed zoom percent as a camera scale, clamped to the zoom limits.
pub(crate) fn parse_zoom(typed: &str) -> Option<f32> {
    let pct = typed.trim().trim_end_matches('%').parse::<f32>().ok()?;
    (pct > 0.0).then(|| (100.0 / pct).clamp(MIN_ZOOM, MAX_ZOOM))
}

/// One image per chunk column, so a change redraws and uploads only the
/// chunks it touches.
#[derive(Resource)]
pub(crate) struct MapArt {
    pub(crate) art: Box<dyn render::Art>,
    /// Indexed by `cy * chunks_wide + cx`.
    pub(crate) chunks: Vec<Handle<Image>>,
    pub(crate) chunks_wide: i32,
    pub(crate) cache: render::LevelCache,
    /// Era, then map, orders, goods, reach, rooms, trees and farms versions,
    /// and level last checked.
    pub(crate) drawn: Option<([u64; 13], i32, bool)>,
    pub(crate) turning: Turning,
}

impl MapArt {
    /// Lets the art follow the time of the year, as far as it is ready to,
    /// and says what it draws now. It waits while nobody looks from above.
    pub(crate) fn turn(&mut self, sim: &Sim, view: &View) -> Year {
        if view.first_person.is_some() {
            return self.art.drawn();
        }
        let want = self.turning.almanac.year(sim.era, &sim.world);
        self.art.year(want)
    }
}

/// The flat map on its way from one time of the year to the next.
#[derive(Default)]
pub(crate) struct Turning {
    almanac: Almanac,
    year: Year,
    /// What is on the level, as last read.
    marks: Vec<render::Decor>,
    /// Chunks that show the time before.
    left: Vec<(i32, i32)>,
}

#[cfg(test)]
impl Turning {
    /// Whether the map shows another year than the land has.
    pub(crate) fn behind(&self) -> bool {
        self.year.cover == 0 || !self.left.is_empty()
    }
}

/// How long a frame may redraw ground only because the year went on.
pub(crate) const TURN_BUDGET: std::time::Duration = std::time::Duration::from_millis(2);

/// Sprite images for creatures, made once at start.
#[derive(Resource)]
pub(crate) struct Looks {
    /// Citizens' and raiders' strips, drawn as first wanted.
    pub(crate) people: PeopleArt,
    /// Indexed by species, then tame.
    pub(crate) animals: Vec<[Handle<Image>; 2]>,
    pub(crate) monsters: HashMap<render::MonsterLook, Handle<Image>>,
    /// How a citizen's strip of frames is cut up, by stage.
    pub(crate) layouts: FrameLayouts,
}

/// How each strip of frames is cut up: one layout for each stage of life
/// (`Pose::strip_len` frames side by side), and one for each kind of
/// creature strip.
#[derive(Default)]
pub(crate) struct FrameLayouts {
    pub(crate) stages: Vec<(LifeStage, Handle<TextureAtlasLayout>)>,
    pub(crate) animal: Handle<TextureAtlasLayout>,
    pub(crate) raider: Handle<TextureAtlasLayout>,
    /// Cave monsters, and great beasts at their own size.
    pub(crate) small: Handle<TextureAtlasLayout>,
    pub(crate) beast: Handle<TextureAtlasLayout>,
}

impl FrameLayouts {
    pub(crate) fn monster(&self, look: render::MonsterLook) -> Handle<TextureAtlasLayout> {
        if look.side() == render::BEAST_SIDE {
            self.beast.clone()
        } else {
            self.small.clone()
        }
    }

    pub(crate) fn of(&self, stage: LifeStage) -> Option<Handle<TextureAtlasLayout>> {
        self.stages
            .iter()
            .find(|(s, _)| *s == stage)
            .map(|(_, l)| l.clone())
    }
}

impl Looks {
    pub(crate) fn animal(&self, species: Species, tame: bool) -> Handle<Image> {
        let i = Species::EVERY
            .iter()
            .position(|&s| s == species)
            .unwrap_or(0);
        self.animals[i][usize::from(tame)].clone()
    }
}

/// The worst wound on each part, as it shows.
fn hurts(body: &sim::Body) -> [render::Hurt; 4] {
    let mut out = [(render::Hurt::None, 0); 4];
    for i in body.injuries() {
        let at = &mut out[i.part as usize];
        // An open wound shows before a dressed one.
        let weight = i.severity + if i.treated { 0 } else { 100 };
        if weight >= at.1 {
            let hurt = match i.wound {
                _ if i.treated => render::Hurt::Dressed,
                sim::Wound::Cut => render::Hurt::Cut,
                sim::Wound::Break => render::Hurt::Break,
                sim::Wound::Burn => render::Hurt::Burn,
            };
            *at = (hurt, weight);
        }
    }
    out.map(|(hurt, _)| hurt)
}

fn kit(worn: impl Iterator<Item = (ItemKind, sim::MaterialId)>) -> render::Kit {
    let mut kit = render::Kit::default();
    for (kind, material) in worn {
        let at = match kind {
            ItemKind::Helm => &mut kit.helm,
            ItemKind::Mail => &mut kit.mail,
            ItemKind::Greaves => &mut kit.greaves,
            ItemKind::Shield => &mut kit.shield,
            _ => continue,
        };
        *at = Some(material);
    }
    kit
}

/// The plain jewellery they wear.
fn jewels(world: &World, id: CitizenId) -> render::Jewels {
    let mut out = render::Jewels::default();
    for item in world.jewels_of(id) {
        let Some(i) = world.items().get(*item) else {
            continue;
        };
        let at = match i.kind {
            ItemKind::Crown => &mut out.crown,
            ItemKind::PlainAmulet => &mut out.amulet,
            ItemKind::PlainRing => &mut out.ring,
            _ => continue,
        };
        *at = Some(render::Jewel {
            metal: i.material,
            gem: world.gem_in(*item),
        });
    }
    out
}

pub(crate) fn raider_look(world: &World, raider: &sim::Raider, looks: sim::Looks) -> CitizenLook {
    let p = world.people().get(raider.person);
    CitizenLook {
        folk: p.folk,
        looks,
        kit: kit(raider.gear.iter().map(|g| (g.kind, g.material))),
        hurts: hurts(&raider.body),
        ..CitizenLook::colony(LifeStage::Adult, p.sex, Outfit::Leather)
    }
}

fn outfit(dress: sim::Dress) -> Outfit {
    match dress {
        sim::Dress::Tunic => Outfit::Tunic,
        sim::Dress::Apron => Outfit::Apron,
        sim::Dress::Coat => Outfit::Coat,
    }
}

/// The bones in a citizen's arms.
fn bones(c: &sim::Citizen) -> Option<sim::MaterialId> {
    let hauled = c.haul.as_ref().filter(|h| h.carrying).map(|h| h.material);
    let fetch = c.craft.as_ref().and_then(|j| j.fetch.as_ref());
    let fetched = fetch.filter(|f| f.carrying).map(|f| f.material);
    hauled.or(fetched).filter(|&m| {
        let class = material::class(m);
        class == material::BONE || class == material::BEAST_BONE
    })
}

/// What the statue `c` carries to its place or to a pile is made of.
fn statue(world: &World, c: &sim::Citizen) -> Option<sim::MaterialId> {
    let set_up = c.build.and_then(|b| b.item).filter(|i| i.carrying);
    let put_away = c.carry.filter(|k| k.carrying).map(|k| k.item);
    let item = world.items().get(set_up.map(|i| i.item).or(put_away)?)?;
    (item.kind == ItemKind::Statue).then_some(item.material)
}

/// `looks` are theirs by [`sim::Looks::of`], which the callers that run
/// each frame keep.
pub(crate) fn citizen_look(
    world: &World,
    id: CitizenId,
    citizen: &sim::Citizen,
    looks: sim::Looks,
) -> CitizenLook {
    let person = citizen.person.map(|id| world.people().get(id));
    let sex = person.map_or(sim::Sex::Male, |p| p.sex);
    let folk = person.map_or(sim::Folk::Men, |p| p.folk);
    CitizenLook {
        folk,
        looks,
        kit: render::Kit {
            jewels: jewels(world, id),
            ..kit(citizen.arms.worn.iter().map(|w| (w.kind, w.material)))
        },
        winter: citizen.sets.winter_on && citizen.clothes > 0,
        heap: citizen
            .haul
            .filter(|h| h.carrying)
            .and_then(|h| heaped(h.material)),
        hurts: hurts(&citizen.body),
        bones: bones(citizen),
        statue: statue(world, citizen),
        ..CitizenLook::colony(world.stage_of(id), sex, outfit(looks.dress))
    }
}

/// Loads that show in a crate: coins by their metal, gems and demon ash.
fn heaped(m: sim::MaterialId) -> Option<sim::MaterialId> {
    if material::is_coins(m) {
        return Some(material::class(m));
    }
    let shown = [
        material::is_rough_gem(m),
        material::cut_gem(m).is_some(),
        material::ash_kind(m).is_some(),
    ];
    shown.contains(&true).then_some(m)
}

/// How a citizen looks, worked out afresh.
pub(crate) fn citizen_look_now(
    world: &World,
    id: CitizenId,
    citizen: &sim::Citizen,
) -> CitizenLook {
    let looks = citizen
        .person
        .map(|p| sim::Looks::of(world.people(), p))
        .unwrap_or_default();
    citizen_look(world, id, citizen, looks)
}

pub(crate) fn export_citizen_sprites(
    path: &std::path::Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let (width, height, rgba) = render::citizen_sheet(&render::Baked::new());
    let sheet = Image::new(
        Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD,
    );
    sheet.try_into_dynamic()?.save(path)?;
    Ok(())
}

/// `frames` images of `side` square, side by side in one.
pub(crate) fn sprite_strip(
    images: &mut Assets<Image>,
    side: usize,
    frames: usize,
    rgba: Vec<u8>,
) -> Handle<Image> {
    let side = side as u32;
    let mut image = Image::new(
        Extent3d {
            width: side * frames as u32,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

/// Giants are drawn larger by their size.
pub(crate) fn animal_scale(species: Species) -> f32 {
    species
        .giant()
        .map_or(1.0, |g| 1.0 + 0.15 * f32::from(g.size - 1))
}

/// How tall a creature sprite is drawn.
fn side(sprite: &Sprite) -> f32 {
    sprite.custom_size.map_or(TILE as f32, |s| s.y)
}

pub(crate) fn creature(image: Handle<Image>, scale: f32) -> Sprite {
    Sprite {
        image,
        custom_size: Some(Vec2::splat(TILE as f32 * scale)),
        ..default()
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ui_buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
    mut next: ResMut<NextState<Screen>>,
    mut buttons: Query<(Entity, &Hovered, &UiButton, &mut BackgroundColor)>,
    alts: Query<(&Hovered, &UiAlt)>,
    parents: Query<&ChildOf>,
    on_scroll: Res<scroll::OnScroll>,
) {
    view.pointer_on_ui = on_scroll.0;
    let mut clicked = None;
    let under: Vec<(Entity, Action)> = buttons
        .iter()
        .filter(|(_, hovered, ..)| hovered.get())
        .map(|(entity, _, button, _)| (entity, button.0))
        .collect();
    view.pointer_on_ui |= !under.is_empty();
    if mouse.just_pressed(MouseButton::Left) {
        // A button inside another takes the click: the outer one counts as
        // hovered too.
        let holds_another = |outer: Entity| {
            under
                .iter()
                .any(|&(inner, _)| parents.iter_ancestors(inner).any(|e| e == outer))
        };
        clicked = under
            .iter()
            .rfind(|(e, _)| !holds_another(*e))
            .map(|(_, action)| *action);
    }
    if mouse.just_pressed(MouseButton::Right) {
        clicked = alts.iter().find(|(h, _)| h.get()).map(|(_, a)| a.0);
    }
    if mouse.just_pressed(MouseButton::Left) || mouse.just_pressed(MouseButton::Right) {
        view.editing = None;
        view.legends.blur();
    }
    match clicked {
        Some(Action::ToTitle) => match sim.autosave() {
            Ok(_) => {
                view.cheats.jump = None;
                next.set(Screen::Title);
            }
            Err(e) => view.status = Some(format!("Could not save, so staying: {e}")),
        },
        Some(action) => dispatch(&mut view, &mut sim, action),
        None => {}
    }
    // Alerts keep their own warning colours.
    for (_, hovered, button, mut color) in &mut buttons {
        if matches!(
            button.0,
            Action::Goto(_) | Action::Units(crate::units::Click::Jump(..))
        ) {
            continue;
        }
        if let Action::FortPhase(i) = button.0 {
            let on = crate::fort::enabled(&sim.world, i);
            *color = BackgroundColor(match (on, hovered.get()) {
                (true, h) => button_color(false, h),
                (false, _) => Color::srgb_u8(26, 26, 32),
            });
            continue;
        }
        let active = match button.0 {
            Action::TogglePause => sim.paused,
            Action::Speed(i) => sim.speed == i,
            action => view.active(action),
        };
        *color = BackgroundColor(button_color(active, hovered.get()));
    }
}

/// Typing into a focused HUD field. Enter applies, Escape cancels.
pub(crate) fn text_entry(
    mut input: MessageReader<KeyboardInput>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
) {
    view.keys_taken = false;
    if let Some(row) = view.rebinding {
        view.keys_taken = true;
        for key in input.read() {
            if key.state == ButtonState::Pressed && keys::rebind(&mut view.binds, row, key.key_code)
            {
                view.rebinding = None;
                view.keep_keys();
            }
        }
        return;
    }
    if view.panel == Some(Panel::History) && view.site_page.is_none() && view.legends.typing() {
        view.keys_taken = true;
        for key in input.read() {
            view.legends.type_key(key);
        }
        return;
    }
    let Some(field) = view.editing else {
        input.clear();
        return;
    };
    view.keys_taken = true;
    for key in input.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        match &key.logical_key {
            Key::Enter => {
                let typed = std::mem::take(&mut view.typed);
                view.editing = None;
                match field {
                    Field::Level => {
                        if let Some(z) = parse_level(&typed, sim.world.map().size().2) {
                            view.z = z;
                        }
                    }
                    Field::Zoom => view.zoom_request = parse_zoom(&typed).or(view.zoom_request),
                    Field::RoleName => {
                        if let Some(role) = roles::current(&sim.world, view.roles.role)
                            && !typed.trim().is_empty()
                        {
                            sim.world.submit(Command::RenameRole {
                                role,
                                name: typed.trim().to_string(),
                            });
                        }
                    }
                    Field::BurrowName => {
                        if let Some(burrow) = current_burrow(&sim.world, view.burrow)
                            && !typed.trim().is_empty()
                        {
                            sim.world.submit(Command::RenameBurrow {
                                burrow,
                                name: typed.trim().to_string(),
                            });
                        }
                    }
                    Field::CitizenFilter => view.citizen_filter = typed.trim().to_string(),
                    Field::HelpFilter => view.help_filter = typed.trim().to_string(),
                    Field::UnitFind => view.units.find = typed.trim().to_string(),
                    Field::BuildFind => view.build_find = typed.trim().to_string(),
                    Field::StampName => view.finish_naming(&sim.world, &typed),
                    Field::StampRename => view.rename_stamp(&typed),
                    Field::SquadName => {
                        if let Some(squad) = squads::current(&sim.world, view.squad)
                            && !typed.trim().is_empty()
                        {
                            sim.world.submit(Command::RenameSquad {
                                squad: squad as u32,
                                name: typed.trim().to_string(),
                            });
                        }
                    }
                }
                return;
            }
            Key::Escape => {
                view.editing = None;
                view.typed.clear();
                return;
            }
            Key::Backspace => {
                view.typed.pop();
            }
            _ => {
                if let Some(text) = &key.text {
                    for c in text.chars() {
                        let name = matches!(
                            field,
                            Field::SquadName
                                | Field::RoleName
                                | Field::BurrowName
                                | Field::CitizenFilter
                                | Field::HelpFilter
                                | Field::UnitFind
                                | Field::BuildFind
                                | Field::StampName
                                | Field::StampRename
                        );
                        let fits = if name {
                            (c.is_ascii_alphanumeric() || c == ' ') && view.typed.len() < 20
                        } else {
                            (c.is_ascii_digit() || c == '.' || c == '-') && view.typed.len() < 6
                        };
                        if fits {
                            view.typed.push(c);
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
    arena: Option<Res<crate::arena::Arena>>,
) {
    if view.keys_taken {
        return;
    }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let ctrl = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    let action = view
        .binds
        .iter()
        .filter(|&&(when, ..)| match when {
            When::Stamping => {
                matches!(view.tool, Tool::Stamp | Tool::FillArea) || view.tool.is_belt()
            }
            When::Shift => shift,
            When::Ctrl => ctrl,
            When::Always => true,
        })
        .find(|&&(_, key, ..)| keys.just_pressed(key))
        .map(|&(_, _, action, _)| action);
    let levels = sim.world.map().size().2;
    match action {
        Some(Action::LevelKey(way) | Action::LevelKeyAlt(way)) => {
            view.step_level(if way == Way::Up { 1 } else { -1 }, levels);
        }
        Some(Action::SpawnCitizen) => {
            if arena.is_some()
                && let Some(at) = view.hover
            {
                sim.world.submit(Command::SpawnCitizen { at });
            }
        }
        Some(action) => dispatch(&mut view, &mut sim, action),
        None => {}
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn camera_controls(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window>,
    sim: Res<Sim>,
    mut view: ResMut<View>,
    mut camera: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    let Projection::Orthographic(ortho) = &mut *projection else {
        return;
    };
    if let Some(scale) = view.zoom_request.take() {
        ortho.scale = scale;
    }
    view.keep_on_followed(&sim.world);
    if let Some(p) = view.look_at.take() {
        let at = tile_world(&view, sim.world.map(), p);
        transform.translation.x = at.x;
        transform.translation.y = at.y;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if scroll.delta.y != 0.0 && !view.pointer_on_ui {
        if shift {
            let levels = sim.world.map().size().2;
            let step = scroll.delta.y.signum() as i32;
            view.step_level(step, levels);
        } else {
            let offset = windows
                .single()
                .ok()
                .and_then(|w| Some(pointer_offset(w.cursor_position()?, w.size())))
                .unwrap_or(Vec2::ZERO);
            let notches = scroll_notches(
                scroll.delta.y,
                scroll.unit,
                view.feel.trackpad_pixels as f32,
            );
            let (scale, centre) = zoom_step(
                ortho.scale,
                transform.translation.truncate(),
                offset,
                notches,
                view.feel.step_factor(),
            );
            ortho.scale = scale;
            transform.translation.x = centre.x;
            transform.translation.y = centre.y;
        }
    }
    let key_notches = zoom_key_notches(
        keys.just_pressed(keys::key_of(&view.binds, Action::ZoomKeyIn)),
        keys.just_pressed(keys::key_of(&view.binds, Action::ZoomKeyOut)),
    );
    if key_notches != 0.0 && !view.keys_taken {
        let offset = windows
            .single()
            .ok()
            .and_then(|w| Some(pointer_offset(w.cursor_position()?, w.size())))
            .unwrap_or(Vec2::ZERO);
        let (scale, centre) = zoom_step(
            ortho.scale,
            transform.translation.truncate(),
            offset,
            key_notches,
            view.feel.step_factor(),
        );
        ortho.scale = scale;
        transform.translation.x = centre.x;
        transform.translation.y = centre.y;
    }
    if view.zoom_notches != 0.0 {
        let notches = std::mem::take(&mut view.zoom_notches);
        let (scale, centre) = zoom_step(
            ortho.scale,
            transform.translation.truncate(),
            Vec2::ZERO,
            notches,
            view.feel.step_factor(),
        );
        ortho.scale = scale;
        transform.translation.x = centre.x;
        transform.translation.y = centre.y;
    }

    view.zoom = ortho.scale;

    let mut pan = Vec2::ZERO;
    for (way, dir) in [
        (Way::Up, Vec2::Y),
        (Way::Down, -Vec2::Y),
        (Way::Left, -Vec2::X),
        (Way::Right, Vec2::X),
    ] {
        let held = [Action::Pan(way), Action::PanAlt(way)]
            .into_iter()
            .any(|a| keys.pressed(keys::key_of(&view.binds, a)));
        if !view.keys_taken && held {
            pan += dir;
        }
    }
    let scale = ortho.scale;
    view.stop_follow_on_pan(pan != Vec2::ZERO, mouse.pressed(MouseButton::Middle));
    transform.translation += (pan * PAN_SPEED * scale * time.delta_secs()).extend(0.0);
    if mouse.pressed(MouseButton::Middle) {
        transform.translation.x -= motion.delta.x * scale;
        transform.translation.y += motion.delta.y * scale;
    }
}

/// Pointer distance from the screen centre in pixels, y up.
pub(crate) fn pointer_offset(cursor: Vec2, window: Vec2) -> Vec2 {
    let from_centre = cursor - window / 2.0;
    Vec2::new(from_centre.x, -from_centre.y)
}

pub(crate) fn pointer(
    windows: Query<&Window>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<View>,
    mut sim: ResMut<Sim>,
    citizens: Query<(&CitizenSprite, &Transform, &Visibility)>,
) {
    let size = sim.world.map().size();
    let cursor = (|| {
        let cursor = windows.single().ok()?.cursor_position()?;
        let (camera, transform) = camera.single().ok()?;
        camera.viewport_to_world_2d(transform, cursor).ok()
    })();
    view.seen = None;
    view.hover = cursor.and_then(|at| {
        if view.iso {
            let hit = pick_through(&view, sim.world.map(), at)?;
            view.seen = Some(hit);
            return Some(Pos::new(hit.x, hit.y, view.z));
        }
        let (x, y) = pick(&view, size, at)?;
        Some(Pos::new(x, y, view.z))
    });

    view.drop_stale_page(&sim.world);
    if !mouse.pressed(MouseButton::Left) {
        view.painted = None;
    }
    let drawn_citizens = || {
        citizens
            .iter()
            .filter(|(.., v)| **v != Visibility::Hidden)
            .map(|(id, t, _)| (id.0, t.translation.truncate()))
    };
    if mouse.just_pressed(MouseButton::Right) {
        let found = !view.pointer_on_ui
            && view.inspect(
                &sim.world,
                cursor.and_then(|at| nearest(at, drawn_citizens())),
            );
        if !found {
            view.act(Action::Back);
        }
    }
    if view.pointer_on_ui {
        return;
    }
    if mouse.just_pressed(MouseButton::Left) {
        match view.tool {
            Tool::Select if view.linking.is_some() || view.lever_link => {
                if let Some(command) = view.click_site(&sim.world) {
                    sim.world.submit(command);
                }
            }
            Tool::Select => {
                view.roles.box_start = None;
                let picked = cursor.and_then(|at| nearest(at, drawn_citizens()));
                if view.pick_citizen_or_site(&sim.world, picked) {
                    view.roles.box_start = view.hover;
                }
            }
            tool if tool.paints() && view.brush => {
                if let Some(at) = view.hover {
                    paint(&mut view, &mut sim, at, at, false);
                    view.painted = Some(at);
                }
            }
            tool if tool.drags() => view.drag_start = view.hover,
            _ => {}
        }
    }
    if let (Some(last), Some(at)) = (view.painted, view.hover)
        && last != at
    {
        paint(&mut view, &mut sim, last, at, true);
        view.painted = Some(at);
    }
    if mouse.just_released(MouseButton::Left)
        && let Some(start) = view.roles.box_start.take()
        && let Some(end) = view.hover
        && start != end
    {
        view.roles.select_box(&sim.world, Area::new(start, end));
        view.panel = Some(Panel::Roles);
    }
    if mouse.just_released(MouseButton::Left)
        && let (Some(start), Some(end)) = (view.drag_start.take(), view.hover)
    {
        let area = Area::new(start, end);
        match view.tool {
            Tool::Capture => view.capture(&sim.world, area),
            Tool::FillArea => view.fill.pick(area),
            Tool::Stamp => {
                let commands = view.stamp_commands(area);
                view.place_stamps(&mut sim.world, commands);
            }
            _ => {
                if let Some(command) = view.command_in(Some(&sim.world), area) {
                    let era = sim.era;
                    view.suggest.note(era, &command, false);
                    view.undo.submit(&mut sim.world, era, command, false);
                }
            }
        }
    }
}

/// Applies the current tool to each tile on the brush stroke from `from`
/// to `to`.
/// The creature drawn nearest `at`, if one is within reach of a click.
pub(crate) fn nearest<I: Copy>(at: Vec2, drawn: impl Iterator<Item = (I, Vec2)>) -> Option<I> {
    let reach = TILE as f32 * 0.75;
    drawn
        .map(|(id, p)| (id, p.distance(at)))
        .filter(|&(_, d)| d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

pub(crate) fn paint(view: &mut View, sim: &mut Sim, from: Pos, to: Pos, more: bool) {
    for p in line(from, to) {
        if let Some(command) = view.command_in(Some(&sim.world), Area::single(p)) {
            view.suggest.note(sim.era, &command, more);
            view.undo.submit(&mut sim.world, sim.era, command, more);
        }
    }
}

/// One tick: the world steps, the news is noted and, if the player set
/// that kind of news to pause, the game pauses.
pub(crate) fn advance(sim: &mut Sim, view: &mut View) {
    sim.world.step();
    if sim.world.tick().is_multiple_of(AUTOSAVE_TICKS) {
        autosave(sim, view);
    }
    observe(sim, view);
}

fn autosave(sim: &Sim, view: &mut View) {
    if sim.dir.is_some()
        && let Err(e) = sim.autosave()
    {
        view.status = Some(format!("Autosave failed: {e}"));
    }
}

fn observe(sim: &mut Sim, view: &mut View) {
    sim.watch.observe(&sim.world);
    for e in sim.world.events() {
        if let Some(line) = life_news(&sim.world, e) {
            view.status = Some(line);
        }
        if let Event::CitizenDied { .. } = e {
            sim.deaths += 1;
        }
    }
    pause_for_news(sim, view);
}

/// Pauses for what the player asked to pause for, and for a great monster
/// that came, whatever they asked: its page opens and stays until closed.
pub(crate) fn pause_for_news(sim: &mut Sim, view: &mut View) {
    if let Some(kind) = sim.watch.take_pause() {
        sim.paused = true;
        view.status = Some(format!("Paused: {}", kind.label()));
    }
    if let Some(arrival) = sim.watch.take_arrival() {
        sim.paused = true;
        view.site_page = Some(hud::SitePage::Beast(arrival.great, arrival.witness));
        view.status = Some(format!("Paused: {}", arrival.kind.label()));
    }
}

pub(crate) fn step_sim(time: Res<Time>, mut sim: ResMut<Sim>, mut view: ResMut<View>) {
    let sim = &mut *sim;
    sim.world.apply_pending();
    if view.cheats.jump.is_some() {
        sim.accumulator = 0.0;
        jump_ahead(sim, &mut view, JUMP_FRAME);
    } else if !sim.paused {
        sim.accumulator += time.delta_secs().min(MAX_CATCH_UP) * SPEEDS[sim.speed];
        while sim.accumulator >= 1.0 {
            sim.accumulator -= 1.0;
            advance(sim, &mut view);
            if sim.paused {
                sim.accumulator = 0.0;
            }
        }
    }
    if view
        .selected
        .is_some_and(|id| !sim.world.citizens().contains(id))
    {
        view.selected = None;
    }
}

/// How long a frame may spend running time ahead.
const JUMP_FRAME: std::time::Duration = std::time::Duration::from_millis(40);

/// Runs one frame's share of the ticks asked for, at least one. News may
/// pause the game meanwhile; the jump goes on and leaves it paused. One
/// autosave follows the last tick.
pub(crate) fn jump_ahead(sim: &mut Sim, view: &mut View, budget: std::time::Duration) {
    let Some(mut jump) = view.cheats.jump else {
        return;
    };
    if *jump.era.get_or_insert(sim.era) != sim.era {
        view.cheats.jump = None;
        return;
    }
    let start = std::time::Instant::now();
    while jump.left > 0 {
        sim.world.step();
        observe(sim, view);
        jump.left -= 1;
        if start.elapsed() >= budget {
            break;
        }
    }
    view.cheats.jump = (jump.left > 0).then_some(jump);
    if jump.left == 0 {
        autosave(sim, view);
    } else {
        view.status = Some(jump.words());
    }
}

/// The plans to mark on other levels: none unless the setting is on, so
/// a level shows only its own plans (the built ghost above still draws).
pub(crate) fn plans_shown(plans: &[Pos], on: bool) -> impl Iterator<Item = Pos> + '_ {
    plans.iter().copied().filter(move |_| on)
}

/// What is drawn over the tiles of level `z` with the player's settings.
pub(crate) fn seen_decor(world: &World, z: i32, feel: &feel::Feel) -> Vec<render::Decor> {
    let mut marks = level_decor(world, z, feel.other_plans == 1);
    if feel.blood == 0 {
        hide_blood(&mut marks);
    }
    marks
}

pub(crate) fn hide_blood(marks: &mut [render::Decor]) {
    for d in marks {
        d.blood = None;
    }
}

/// Everything drawn over the tiles of level `z`.
/// `other_plans` also draws the plans on the levels above and below.
pub(crate) fn level_decor(world: &World, z: i32, other_plans: bool) -> Vec<render::Decor> {
    let map = world.map();
    let lost = world.unreachable_jobs();
    let jobs = world.jobs().iter().map(|(id, j)| {
        let mark = Mark {
            kind: j.kind,
            priority: j.priority,
            blueprint: j.blueprint,
            unreachable: lost.contains(&id),
        };
        (j.target, mark)
    });
    let mut marks = render::designations(map, jobs, z);
    let (wide, tall, _) = map.size();
    let lands = Lands::of(world.world_map(), (wide, tall));
    render::lay_lands(map, &mut marks, &lands);
    let waiting = world.waiting_on_trees();
    let plans: Vec<Pos> = world
        .jobs()
        .iter()
        .map(|(_, j)| j.target)
        .chain(world.sites().keys().copied())
        .chain(waiting.iter().map(|&(p, _)| p))
        .chain(world.planned_farms().iter().copied())
        .collect();
    render::lay_above(map, &mut marks, plans_shown(&plans, other_plans), z);
    render::lay_elsewhere(map, &mut marks, plans_shown(&plans, other_plans), z);
    let piles = world
        .piles()
        .iter()
        .filter_map(|(&p, pile)| Some((p, Goods::new(pile.material, pile.amount)?)))
        .chain(
            world
                .belt_loads()
                .iter()
                .filter_map(|(&p, l)| Some((p, Goods::new(l.material, l.amount)?))),
        )
        .chain(
            world
                .carts()
                .iter()
                .filter_map(|(&p, c)| Some((p, Goods::new(c.material, c.amount)?))),
        );
    render::lay_ground(
        map,
        &mut marks,
        world
            .stockpile()
            .iter()
            .chain(world.planned_stockpile())
            .copied(),
        piles,
        z,
    );
    let sx = map.size().0;
    for tile in world.burrows().values().flat_map(|b| b.tiles.iter()) {
        if tile.z == z {
            marks[(tile.y * sx + tile.x) as usize].burrow = true;
        }
    }
    for p in world.gather_zone() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].gather = true;
        }
    }
    for p in world.fires().keys() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].fire = true;
        }
    }
    for p in world.carts().keys() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].cart = true;
        }
    }
    for (p, &depth) in world.flowing_water() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].water = depth;
        }
    }
    for (p, &depth) in world.magma() {
        if p.z == z {
            marks[(p.y * sx + p.x) as usize].magma = depth;
        }
    }
    render::lay_rooms(
        map,
        &mut marks,
        world.furniture().iter().map(|(&p, &f)| (p, f)),
        world
            .sites()
            .iter()
            .flat_map(|(&p, s)| {
                let mut tiles = vec![(p, s.piece)];
                if let Piece::Furniture(f @ (Furniture::Workshop(_) | Furniture::Ballista)) =
                    s.piece
                {
                    let annex = Piece::Furniture(Furniture::Annex);
                    tiles.extend(
                        f.footprint(p)
                            .into_iter()
                            .filter(|&q| q != p)
                            .map(|q| (q, annex)),
                    );
                }
                tiles
            })
            .chain(waiting.iter().copied()),
        world.zones().iter().map(|(_, z)| (z.area, z.kind)),
        z,
    );
    let engines = world.engines().iter().filter_map(|(&p, e)| {
        let piece = *world.furniture().get(&p)?;
        Some((p, piece, e.facing))
    });
    render::lay_facings(map, &mut marks, engines, z);
    render::lay_cold(map, &mut marks, world.cold_shops(), z);
    render::lay_graves(map, &mut marks, world.graves().keys().copied(), z);
    let pits = world.zones().iter().filter(|(_, zone)| {
        zone.kind == sim::ZoneKind::BurialPit
            && (zone.area.min().z..=zone.area.max().z).contains(&z)
    });
    let pits = pits
        .flat_map(|(_, zone)| zone.area.positions())
        .filter(|&p| world.map().walkable(p))
        .map(|p| (p, world.pits().get(&p).map_or(0, Vec::len)));
    render::lay_pits(map, &mut marks, pits, z);
    let statues = (world.furniture().keys()).filter(|p| p.z == z);
    let statues = statues.filter_map(|&p| Some((p, world.statue_at(p)?.shows)));
    render::lay_statues(map, &mut marks, statues, z);
    render::lay_made(
        map,
        &mut marks,
        world
            .furniture()
            .keys()
            .filter(|p| p.z == z)
            .map(|&p| (p, world.furniture_made(p))),
        z,
    );
    render::lay_made(
        map,
        &mut marks,
        world
            .mechanisms()
            .keys()
            .filter_map(|&p| Some((p, world.door_material(p)?))),
        z,
    );
    let blood = world.blood_seen().iter().map(|(&p, &look)| (p, look));
    render::lay_blood(map, &mut marks, blood, z);
    render::lay_mechs(
        map,
        &mut marks,
        world
            .mechanisms()
            .iter()
            .map(|(&p, m)| (p, mech_look(m, world.tick(), world.pipe_wet(p)))),
        z,
    );
    let gems = world.placed_items().keys();
    let gems = gems.filter_map(|&p| Some((p, world.gem_at(p)?)));
    render::lay_gems(map, &mut marks, gems, z);
    let items = world.item_tiles().iter().filter_map(|(&p, ids)| {
        let id = *ids.first()?;
        let item = world.items().get(id)?;
        let mut below = ids[1..].iter().filter_map(|&id| world.items().get(id));
        let look = ItemLook {
            kind: item.kind,
            material: render::looks_made_of(world, item),
            quality: item.quality,
            below: [0; 2].map(|_| {
                let item = below.next()?;
                Some((item.kind, render::looks_made_of(world, item)))
            }),
            more: ids.len() > 3,
            gem: world.gem_in(id),
        };
        Some((p, look))
    });
    render::lay_items(map, &mut marks, items, z);
    let bins = world.store_bins().iter().filter_map(|(&p, &id)| {
        let made = world.items().get(id)?.material;
        Some((
            p,
            render::bins::BinLook::at(world, p, world.store_bin(p)?),
            made,
        ))
    });
    render::lay_bins(map, &mut marks, bins, z);
    render::lay_plots(
        map,
        &mut marks,
        world.farms().iter().map(|(&p, plot)| {
            let look = PlotLook {
                crop: plot.crop.map(|c| c.kind),
                stage: render::PlotStage::of(plot.crop),
                fed: world.fertilized_left(p) > 0,
                soil: false,
            };
            (p, look)
        }),
        z,
    );
    render::lay_plots(
        map,
        &mut marks,
        world.planned_farms().iter().map(|&p| {
            let look = PlotLook {
                crop: None,
                stage: render::PlotStage::Planned,
                fed: false,
                soil: false,
            };
            (p, look)
        }),
        z,
    );
    render::lay_plots(
        map,
        &mut marks,
        world.soil_orders().keys().map(|&p| {
            let look = PlotLook {
                crop: None,
                stage: render::PlotStage::Planned,
                fed: false,
                soil: true,
            };
            (p, look)
        }),
        z,
    );
    render::lay_plants(
        map,
        &mut marks,
        (world.plants().iter().filter(|(p, _)| p.z == z)).map(|(&p, plant)| {
            let form = render::tree_form(p);
            let (land, wet) = lands.round(map, p);
            let look = PlantLook {
                kind: plant.kind,
                grown: plant.grown(),
                ripe: plant.ripe,
                marked: world.orchard().contains_key(&p),
                form: plant.kind.wood().map_or(form % 2, |_| form),
                land,
                wet,
            };
            (p, look)
        }),
        z,
    );
    render::lay_trees(
        map,
        &mut marks,
        world
            .tree_parts()
            .filter(|(p, ..)| p.z == z)
            .map(|(p, part, marked)| (p, TreeLook::of(world, p, part, marked))),
        z,
    );
    let snow = (world.snow_taken().iter(), world.snow_depth());
    render::lay_taken_snow(map, &mut marks, snow.0, snow.1, z);
    render::lay_trees_above(
        map,
        &mut marks,
        world
            .tree_parts()
            .map(|(p, part, _)| (p, part, world.cavern_of(p).is_some())),
        z,
    );
    marks
}

/// Era, then map, orders, goods, reach, rooms, trees, farms, plants,
/// plan setting, magma benches gone cold, blood, and where snow was taken: what a
/// drawn map depends on besides the view and the time of the year.
pub(crate) fn map_versions(sim: &Sim, view: &View) -> [u64; 13] {
    let world = &sim.world;
    let cold = world.cold_shops().fold(0u64, |key, (p, _)| {
        let at = (p.z as u64) << 40 | (p.y as u64) << 20 | p.x as u64;
        key.wrapping_mul(31).wrapping_add(at + 1)
    });
    [
        sim.era,
        world.map().version(),
        world.orders_version(),
        world.goods_version(),
        world.reach_version(),
        world.rooms_version(),
        world.trees_version(),
        world.farms_version(),
        world.plants_version(),
        u64::from(view.feel.other_plans),
        cold,
        match view.feel.blood {
            0 => 0,
            _ => 1 + world.blood_version(),
        },
        // What is left on those tiles goes by how deep it lies all around.
        match world.snow_taken().is_empty() {
            true => 0,
            false => world.snow_takes() << 16 | u64::from(world.snow_depth()),
        },
    ]
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_map(
    sim: Res<Sim>,
    view: Res<View>,
    mut art: ResMut<MapArt>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut water: Pools,
    pools: Query<(Entity, &Pool)>,
    sprites: Query<(Entity, &Sprite), With<TopDown>>,
) {
    if view.iso {
        return;
    }
    let map = sim.world.map();
    let world = &sim.world;
    let art = &mut *art;
    let year = art.turn(&sim, &view);
    let key = (map_versions(&sim, &view), view.z, view.deep);
    let same = art.drawn == Some(key);
    if same && art.turning.year == year && art.turning.left.is_empty() {
        return;
    }
    let Turning {
        year: was,
        marks,
        left,
        ..
    } = &mut art.turning;
    let size = map.size();
    if *was != year {
        *was = year;
        let (wide, tall) = (size.0 / CHUNK, size.1 / CHUNK);
        *left = (0..tall)
            .flat_map(|cy| (0..wide).map(move |cx| (cx, cy)))
            .collect();
    }
    let mut dirty = Vec::new();
    if !same {
        *marks = seen_decor(world, view.z, &view.feel);
        dirty = art.cache.dirty_chunks(map, marks, view.z, view.deep);
        left.retain(|chunk| !dirty.contains(chunk));
    }
    let mut dirty = dirty.into_iter();
    let mut meshes = meshes.filter(|_| water.ready());
    let started = std::time::Instant::now();
    while let Some((cx, cy)) = dirty.next().or_else(|| {
        // A chunk is drawn whole, which takes about as long again.
        let more = started.elapsed() < TURN_BUDGET / 2;
        more.then(|| left.pop()).flatten()
    }) {
        let chunk = (cy * art.chunks_wide + cx) as usize;
        let handle = &art.chunks[chunk];
        let mut wet = false;
        if let Some(mut image) = images.get_mut(handle)
            && let Some(data) = &mut image.data
        {
            render::draw_chunk(&*art.art, map, marks, view.z, view.deep, (cx, cy), data);
            let level = (view.z, view.deep);
            wet = meshes.is_some()
                && render::part_chunk_water(&*art.art, map, marks, level, (cx, cy), data);
        }
        let pool = pools.iter().find(|(_, pool)| pool.0 == chunk);
        let sprite = sprites.iter().find(|(_, s)| s.image == *handle);
        let Some(meshes) = meshes.as_mut().filter(|_| wet) else {
            if let Some((pool, _)) = pool {
                commands.entity(pool).despawn();
                if let Some((sprite, _)) = sprite {
                    commands.entity(sprite).remove::<Under>();
                }
            }
            continue;
        };
        if pool.is_none()
            && let Some(sheet) = water.sheet(handle.clone(), (false, 0), size, (0.0, 1.0))
        {
            let (x, y) = render::chunk_center(size, cx, cy);
            commands.spawn((
                Pool(chunk),
                Mesh2d(meshes.add(Rectangle::from_length((CHUNK * TILE) as f32))),
                MeshMaterial2d(sheet),
                Transform::from_xyz(x, y, 0.0),
                TopDown,
                DespawnOnExit(Screen::Playing),
            ));
            if let Some((sprite, _)) = sprite {
                commands.entity(sprite).insert(Under);
            }
        }
    }
    art.drawn = Some(key);
}

/// Sim time in ticks, with the fraction of the tick under way.
pub(crate) fn sim_time(sim: &Sim) -> f32 {
    sim.world.tick() as f32 + sim.accumulator
}

/// Shown on the viewed level, and only where the player has seen the
/// ground, so cave animals stay hidden until a breach.
pub(crate) fn seen_on(p: Pos, view: &View, map: &sim::Map) -> Visibility {
    if map.get(p).is_some_and(|t| t.revealed()) {
        visible_on(p.z, view)
    } else {
        Visibility::Hidden
    }
}

pub(crate) fn visible_on(z: i32, view: &View) -> Visibility {
    if (view.iso && (view.z - render::iso::DEPTH..=view.z).contains(&z)) || z == view.z {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Cuts the sprite to frame `index` of its look's strip.
fn show_frame(sprite: &mut Sprite, looks: &Looks, stage: LifeStage, index: usize) {
    let Some(layout) = looks.layouts.of(stage) else {
        return;
    };
    show_strip(sprite, layout, index);
}

/// Shows frame `index` of the strip cut up by `layout`.
fn show_strip(sprite: &mut Sprite, layout: Handle<TextureAtlasLayout>, index: usize) {
    let same = sprite
        .texture_atlas
        .as_ref()
        .is_some_and(|a| a.index == index && a.layout == layout);
    if !same {
        sprite.texture_atlas = Some(TextureAtlas { layout, index });
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn sync_citizens(
    mut commands: Commands,
    sim: Res<Sim>,
    mut looks: ResMut<Looks>,
    mut images: ResMut<Assets<Image>>,
    view: Res<View>,
    mut sprites: Query<
        (
            Entity,
            &CitizenSprite,
            &mut Glide,
            &mut Sprite,
            &mut Transform,
            &mut Visibility,
            &mut anim::Flinch,
        ),
        Without<SelectMarker>,
    >,
    mut select: Query<(&mut Transform, &mut Visibility), With<SelectMarker>>,
) {
    let world = &sim.world;
    let size = world.map().size();
    let now = sim_time(&sim);
    let clock = anim::Clock {
        now,
        ticks_per_sec: if sim.paused { 0.0 } else { SPEEDS[sim.speed] },
    };
    let mut glides = BTreeMap::new();
    let crowd = Crowd::of(world);
    let depth = Depth::new(size);
    let spot = |p: Pos, id: CitizenId| {
        crowd.spot(render::tile_center(size, p.x, p.y), p, Who::citizen(id))
    };
    for (entity, id, mut glide, ..) in &mut sprites {
        let Some(citizen) = world.citizens().get(id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        glide.follow(citizen.pos, spot(citizen.pos, id.0), now, MOVE_TICKS as f32);
        if !glide.moving(now)
            && citizen.path.is_empty()
            && let Some(way) = anim::toward(world, id.0)
        {
            glide.way = way;
        }
        glides.insert(id.0, *glide);
    }

    // A sprite not yet spawned stands already facing what it will face.
    let newcomer = |id: CitizenId, at: Pos| {
        let mut glide = Glide::standing(at, spot(at, id));
        if let Some(way) = anim::toward(world, id) {
            glide.way = way;
        }
        glide
    };

    // Resolve all glides before drawing babies, so a bundle uses the
    // carrier's current animation even if its entity is visited first.
    let pose = |id, p, stage, glide: Glide| {
        if stage == LifeStage::Baby {
            if let Some(carrying) = world.baby_carrier(id) {
                let at = world.citizens().get(carrying).expect("carrier is live").pos;
                let carrier = glides
                    .get(&carrying)
                    .copied()
                    .unwrap_or_else(|| newcomer(carrying, at));
                let offset = Vec2::new(if carrier.facing_left { -7.0 } else { 7.0 }, 0.0);
                let held = carrier.at(now);
                let z = depth.above(depth.of(held.y, Who::citizen(carrying)));
                return ((held + offset).extend(z), carrier.way, at.z);
            }
            let drawn = glide.at(now) - Vec2::Y * 7.0;
            return (
                drawn.extend(depth.of(drawn.y, Who::citizen(id))),
                glide.way,
                p,
            );
        }
        let drawn = glide.at(now);
        (
            drawn.extend(depth.of(drawn.y, Who::citizen(id))),
            glide.way,
            p,
        )
    };
    let mut selected = None;
    for (_, id, glide, mut sprite, mut transform, mut visibility, mut flinch) in &mut sprites {
        let Some(c) = world.citizens().get(id.0) else {
            continue;
        };
        let mut look = citizen_look(world, id.0, c, looks.people.looks(world, c.person));
        let (at, way, z) = pose(id.0, c.pos.z, look.stage, *glide);
        let (facing, mirrored) = people_art::shown(way, view.iso, view.rot);
        look.facing = facing;
        let image = looks.people.citizen(look, &mut images);
        if sprite.image != image {
            sprite.image = image;
        }
        show_frame(
            &mut sprite,
            &looks,
            look.stage,
            anim::strip_index(world, id.0, look.stage, &glide, clock),
        );
        let hit = flinch.flashing(c.body.harm(), clock);
        let tint = if hit {
            Color::srgb(1.0, 0.55, 0.55)
        } else {
            Color::WHITE
        };
        if sprite.color != tint {
            sprite.color = tint;
        }
        transform.translation = placed(&view, world.map(), at, z, side(&sprite));
        sprite.flip_x = mirrored;
        *visibility = visible_on(z, &view);
        if view.selected == Some(id.0) && z == view.z {
            let marked = if look.stage == LifeStage::Baby {
                at
            } else {
                glide.at(now).extend(0.0)
            };
            selected = Some(placed(&view, world.map(), marked, z, TILE as f32).truncate());
        }
    }
    for (id, c) in world.citizens().iter() {
        if !glides.contains_key(&id) {
            let mut look = citizen_look(world, id, c, looks.people.looks(world, c.person));
            let glide = newcomer(id, c.pos);
            let (at, way, z) = pose(id, c.pos.z, look.stage, glide);
            let (facing, mirrored) = people_art::shown(way, view.iso, view.rot);
            look.facing = facing;
            let mut sprite = creature(looks.people.citizen(look, &mut images), 1.0);
            sprite.flip_x = mirrored;
            show_frame(
                &mut sprite,
                &looks,
                look.stage,
                anim::strip_index(world, id, look.stage, &glide, clock),
            );
            commands.spawn((
                sprite,
                Transform::from_translation(placed(&view, world.map(), at, z, TILE as f32)),
                visible_on(z, &view),
                glide,
                CitizenSprite(id),
                anim::Flinch::new(c.body.harm()),
            ));
        }
    }
    if let Ok((mut transform, mut visibility)) = select.single_mut() {
        match selected {
            Some(at) => {
                transform.translation = at.extend(9.0);
                *visibility = Visibility::Inherited;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
}

/// How somebody dead looks: as in life, without what they wore in a fight.
pub(crate) fn body_look(world: &World, who: sim::PersonId, looks: sim::Looks) -> CitizenLook {
    let p = world.people().get(who);
    if world.only_bones(who) {
        return CitizenLook {
            shroud: render::Shroud::Bones,
            ..CitizenLook::colony(LifeStage::Adult, sim::Sex::Male, render::Outfit::Tunic)
        };
    }
    let died = p.gone.map_or(world.people().year, |(year, _)| year);
    let old = p.age(died) >= p.folk.old_age();
    let stage = if old {
        LifeStage::Elder
    } else {
        LifeStage::Adult
    };
    CitizenLook {
        folk: p.folk,
        looks,
        shroud: if world.is_stranger(who) {
            render::Shroud::Sacking
        } else {
            render::Shroud::Linen
        },
        ..CitizenLook::colony(stage, p.sex, outfit(looks.dress))
    }
}

/// Paler than the living.
const PALLOR: Color = Color::srgb(0.74, 0.77, 0.86);

/// Draws the dead where they lie, or in the arms of whoever carries them.
#[allow(clippy::type_complexity)]
pub(crate) fn sync_bodies(
    mut commands: Commands,
    sim: Res<Sim>,
    mut looks: ResMut<Looks>,
    mut images: ResMut<Assets<Image>>,
    view: Res<View>,
    bearers: Query<(&CitizenSprite, &Glide), Without<BodySprite>>,
    mut sprites: Query<(
        Entity,
        &BodySprite,
        &mut Glide,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let world = &sim.world;
    if world.remains().is_empty() && sprites.is_empty() {
        return;
    }
    let size = world.map().size();
    let now = sim_time(&sim);
    let depth = Depth::new(size);
    let stand = |who: sim::PersonId, r: &sim::Remains| {
        let bearer = world.bearer(who);
        if let Some(carried) = bearer.and_then(|b| bearers.iter().find(|(s, _)| s.0 == b)) {
            return *carried.1;
        }
        let at = bearer
            .and_then(|b| world.citizens().get(b))
            .map_or(r.pos, |c| c.pos);
        let centre = render::tile_center(size, at.x, at.y);
        Glide::standing(at, motion::spot(centre, Who::body(who)))
    };
    let place = |who: sim::PersonId, glide: &Glide| {
        let at = glide.at(now);
        let at = match world.bearer(who) {
            Some(b) => (at - Vec2::Y * 5.0).extend(depth.above(depth.of(at.y, Who::citizen(b)))),
            // Whoever stands there stands in front.
            None => {
                // Bones lie under the bodies beside them.
                let back = if world.only_bones(who) { 1.0 } else { 0.5 };
                at.extend(depth.of(at.y + TILE as f32 * back, Who::body(who)))
            }
        };
        let z = glide.tile().z;
        (
            placed(&view, world.map(), at, z, TILE as f32),
            visible_on(z, &view),
        )
    };
    let mut seen = std::collections::HashSet::new();
    for (entity, body, mut glide, mut sprite, mut transform, mut visibility) in &mut sprites {
        let Some(r) = world.remains().get(&body.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.insert(body.0);
        *glide = stand(body.0, r);
        let look = body_look(world, body.0, looks.people.looks(world, Some(body.0)));
        let image = looks.people.citizen(look, &mut images);
        if sprite.image != image {
            sprite.image = image;
        }
        (transform.translation, *visibility) = place(body.0, &glide);
    }
    for (&who, r) in world
        .remains()
        .iter()
        .filter(|(who, _)| !seen.contains(who))
    {
        let look = body_look(world, who, looks.people.looks(world, Some(who)));
        let mut sprite = creature(looks.people.citizen(look, &mut images), 1.0);
        sprite.color = PALLOR;
        show_frame(
            &mut sprite,
            &looks,
            look.stage,
            render::Pose::Dead.start(look.stage),
        );
        let glide = stand(who, r);
        let (at, visibility) = place(who, &glide);
        let at = Transform::from_translation(at);
        commands.spawn((sprite, at, visibility, glide, BodySprite(who)));
    }
}

pub(crate) fn sync_animals(
    mut commands: Commands,
    sim: Res<Sim>,
    looks: Res<Looks>,
    view: Res<View>,
    mut sprites: Query<(
        Entity,
        &AnimalSprite,
        &mut Glide,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let size = sim.world.map().size();
    let now = sim_time(&sim);
    let clock = anim::Clock {
        now,
        ticks_per_sec: if sim.paused { 0.0 } else { SPEEDS[sim.speed] },
    };
    let crowd = Crowd::of(&sim.world);
    let depth = Depth::new(size);
    let at_depth = |at: Vec2, who| at.extend(depth.of(at.y, who));
    let mut seen = Vec::with_capacity(sim.world.animals().len());
    for (entity, id, mut glide, mut sprite, mut transform, mut visibility) in &mut sprites {
        let Some(animal) = sim.world.animals().get(id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.push(id.0);
        let look = looks.animal(animal.species, animal.tame());
        if sprite.image != look {
            sprite.image = look;
        }
        let habits = animal.species.habits();
        let ticks = if animal.fleeing {
            habits.run_ticks
        } else {
            habits.walk_ticks
        };
        let p = animal.pos;
        let to = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::animal(id.0));
        glide.follow(p, to, now, ticks as f32);
        transform.translation = placed(
            &view,
            sim.world.map(),
            at_depth(glide.at(now), Who::animal(id.0)),
            p.z,
            side(&sprite),
        );
        sprite.flip_x = glide.facing_left;
        let index = anim::animal_index(
            glide.moving(now),
            ticks as f32,
            anim::step_of(&glide, now),
            clock,
            Who::animal(id.0),
        );
        show_strip(&mut sprite, looks.layouts.animal.clone(), index);
        *visibility = seen_on(p, &view, sim.world.map());
    }
    for (id, animal) in sim.world.animals().iter() {
        if !seen.contains(&id) {
            let p = animal.pos;
            let at = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::animal(id));
            let glide = Glide::standing(p, at);
            let mut sprite = creature(
                looks.animal(animal.species, animal.tame()),
                0.9 * animal_scale(animal.species),
            );
            let index = anim::animal_index(
                false,
                1.0,
                anim::step_of(&glide, now),
                clock,
                Who::animal(id),
            );
            show_strip(&mut sprite, looks.layouts.animal.clone(), index);
            commands.spawn((
                sprite,
                Transform::from_translation(placed(
                    &view,
                    sim.world.map(),
                    at_depth(at, Who::animal(id)),
                    p.z,
                    TILE as f32 * 0.9,
                )),
                seen_on(p, &view, sim.world.map()),
                glide,
                AnimalSprite(id),
            ));
        }
    }
}

/// What a raider is doing, from the sim.
fn raider_facts(world: &World, raider: &sim::Raider, glide: &Glide, now: f32) -> anim::RaiderFacts {
    anim::RaiderFacts {
        moving: glide.moving(now),
        down: raider.body.harm() >= sim::DOWN_AT,
        fighting: anim::citizen_beside(world, raider.pos),
        hammer: raider.gear.iter().any(|g| g.kind == sim::ItemKind::Hammer),
    }
}

pub(crate) fn sync_raiders(
    mut commands: Commands,
    sim: Res<Sim>,
    mut looks: ResMut<Looks>,
    mut images: ResMut<Assets<Image>>,
    view: Res<View>,
    mut sprites: Query<(
        Entity,
        &RaiderSprite,
        &mut Glide,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let world = &sim.world;
    let size = world.map().size();
    let now = sim_time(&sim);
    let clock = anim::Clock {
        now,
        ticks_per_sec: if sim.paused { 0.0 } else { SPEEDS[sim.speed] },
    };
    let crowd = Crowd::of(world);
    let depth = Depth::new(size);
    let at_depth = |at: Vec2, who| at.extend(depth.of(at.y, who));
    let layout = looks.layouts.raider.clone();
    let mut strip_of = |raider: &sim::Raider, way| {
        let theirs = looks.people.looks(world, Some(raider.person));
        let mut look = raider_look(world, raider, theirs);
        let (facing, mirrored) = people_art::shown(way, view.iso, view.rot);
        look.facing = facing;
        (looks.people.raider(look, &mut images), mirrored)
    };
    let mut seen = Vec::new();
    for (entity, id, mut glide, mut sprite, mut transform, mut visibility) in &mut sprites {
        let Some(raider) = world.raiders().get(id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.push(id.0);
        let p = raider.pos;
        let to = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::raider(id.0));
        glide.follow(p, to, now, MOVE_TICKS as f32);
        if !glide.moving(now)
            && let Some(way) = anim::raider_toward(world, p)
        {
            glide.way = way;
        }
        transform.translation = placed(
            &view,
            world.map(),
            at_depth(glide.at(now), Who::raider(id.0)),
            p.z,
            side(&sprite),
        );
        let (image, mirrored) = strip_of(raider, glide.way);
        if sprite.image != image {
            sprite.image = image;
        }
        sprite.flip_x = mirrored;
        let index = anim::raider_index(
            raider_facts(world, raider, &glide, now),
            anim::step_of(&glide, now),
            clock,
            Who::raider(id.0),
        );
        show_strip(&mut sprite, layout.clone(), index);
        sprite.color = if raider.body.hurt() {
            Color::srgb(1.0, 0.6, 0.6)
        } else if world.raider_hidden(raider.band) {
            Color::srgba(1.0, 1.0, 1.0, 0.4)
        } else {
            Color::WHITE
        };
        *visibility = visible_on(p.z, &view);
    }
    for (id, raider) in world.raiders().iter() {
        if !seen.contains(&id) {
            let p = raider.pos;
            let at = crowd.spot(render::tile_center(size, p.x, p.y), p, Who::raider(id));
            let mut glide = Glide::standing(p, at);
            if let Some(way) = anim::raider_toward(world, p) {
                glide.way = way;
            }
            let (image, mirrored) = strip_of(raider, glide.way);
            let mut sprite = creature(image, 0.9);
            sprite.flip_x = mirrored;
            let index = anim::raider_index(
                raider_facts(world, raider, &glide, now),
                anim::step_of(&glide, now),
                clock,
                Who::raider(id),
            );
            show_strip(&mut sprite, layout.clone(), index);
            commands.spawn((
                sprite,
                Transform::from_translation(placed(
                    &view,
                    world.map(),
                    at_depth(at, Who::raider(id)),
                    p.z,
                    TILE as f32 * 0.9,
                )),
                visible_on(p.z, &view),
                glide,
                RaiderSprite(id),
            ));
        }
    }
}

/// How big a monster is drawn, in tiles: bigger the tougher it is.
pub(crate) fn monster_scale(breed: sim::MonsterBreed) -> f32 {
    use sim::MonsterBreed::*;
    match breed {
        CaveSpider => 0.5,
        CaveCrawler => 0.6,
        Megabeast(_) => 1.8,
        Forgotten => 1.5,
        Demon => 2.0,
    }
}

/// The kind of the lore beast a megabeast monster is.
pub(crate) fn lore_kind(beasts: &[sim::Megabeast], breed: sim::MonsterBreed) -> sim::BeastKind {
    match breed {
        sim::MonsterBreed::Megabeast(i) => beasts
            .get(usize::from(i))
            .map_or(sim::BeastKind::Wyrm, |b| b.kind),
        _ => sim::BeastKind::Wyrm,
    }
}

pub(crate) fn monster_look(world: &World, m: &sim::Monster) -> render::MonsterLook {
    let kind = lore_kind(&world.people().lore.beasts, m.breed);
    render::MonsterLook::of(m.breed, kind, m.id)
}

/// What a monster is doing, from the sim.
fn monster_facts(world: &World, m: &sim::Monster, glide: &Glide, now: f32) -> anim::MonsterFacts {
    anim::MonsterFacts {
        moving: glide.moving(now),
        fighting: anim::citizen_beside(world, m.pos),
    }
}

pub(crate) fn sync_monsters(
    mut commands: Commands,
    sim: Res<Sim>,
    looks: Res<Looks>,
    view: Res<View>,
    mut sprites: Query<(
        Entity,
        &MonsterSprite,
        &mut Glide,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let world = &sim.world;
    let size = world.map().size();
    let now = sim_time(&sim);
    let clock = anim::Clock {
        now,
        ticks_per_sec: if sim.paused { 0.0 } else { SPEEDS[sim.speed] },
    };
    let crowd = Crowd::of(world);
    let depth = Depth::new(size);
    let spot = |m: &sim::Monster| {
        let who = Who::monster(m.id);
        let (x, y) = render::tile_center(size, m.pos.x, m.pos.y);
        (
            Vec2::new(x, y) + crowd.slot(m.pos, who).unwrap_or(Vec2::ZERO),
            who,
        )
    };
    let mut seen = Vec::new();
    for (entity, id, mut glide, mut sprite, mut transform, mut visibility) in &mut sprites {
        let Some(m) = world.monsters().iter().find(|m| m.id == id.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        seen.push(id.0);
        let (to, who) = spot(m);
        glide.follow(m.pos, to, now, MOVE_TICKS as f32);
        let at = glide.at(now);
        transform.translation = placed(
            &view,
            world.map(),
            at.extend(depth.of(at.y, who)),
            m.pos.z,
            side(&sprite),
        );
        let index = anim::monster_index(
            monster_facts(world, m, &glide, now),
            anim::step_of(&glide, now),
            clock,
            who,
        );
        show_strip(
            &mut sprite,
            looks.layouts.monster(monster_look(world, m)),
            index,
        );
        sprite.flip_x = glide.facing_left;
        sprite.color = if m.body.hurt() {
            Color::srgb(1.0, 0.6, 0.6)
        } else {
            Color::WHITE
        };
        *visibility = visible_on(m.pos.z, &view);
    }
    for m in world.monsters().iter().filter(|m| !seen.contains(&m.id)) {
        let (at, who) = spot(m);
        let glide = Glide::standing(m.pos, at);
        let look = monster_look(world, m);
        let mut sprite = creature(looks.monsters[&look].clone(), monster_scale(m.breed));
        let index = anim::monster_index(
            monster_facts(world, m, &glide, now),
            anim::step_of(&glide, now),
            clock,
            who,
        );
        show_strip(&mut sprite, looks.layouts.monster(look), index);
        let height = side(&sprite);
        commands.spawn((
            sprite,
            Transform::from_translation(placed(
                &view,
                world.map(),
                at.extend(depth.of(at.y, who)),
                m.pos.z,
                height,
            )),
            visible_on(m.pos.z, &view),
            glide,
            MonsterSprite(m.id),
        ));
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn markers(
    sim: Res<Sim>,
    view: Res<View>,
    flat: Res<Flat>,
    mut boxed: ResMut<IsoBox>,
    mut hover: Query<
        (&mut Transform, &mut Visibility, &mut Sprite),
        (
            With<HoverMarker>,
            Without<DragMarker>,
            Without<SelectMarker>,
        ),
    >,
    mut drag: Query<
        (&mut Transform, &mut Visibility, &mut Sprite),
        (
            With<DragMarker>,
            Without<HoverMarker>,
            Without<SelectMarker>,
        ),
    >,
) {
    let size = sim.world.map().size();
    let t = TILE as f32;
    if let Ok((mut transform, mut visibility, mut sprite)) = hover.single_mut() {
        match view.hover {
            Some(p) if !view.pointer_on_ui => {
                let shown = view.seen.filter(|_| view.iso).unwrap_or(p);
                let at = tile_world(&view, sim.world.map(), shown);
                transform.translation = Vec3::new(at.x, at.y, 5.0);
                mark(&view, &flat, &mut sprite, 1.0);
                *visibility = Visibility::Inherited;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
    if let Ok((mut transform, mut visibility, mut sprite)) = drag.single_mut() {
        let corners = match (view.drag_start, view.hover) {
            (Some(a), Some(b)) => Some((a, b)),
            (None, Some(p)) if !view.pointer_on_ui => match view.tool {
                Tool::Build(Piece::Furniture(Furniture::Workshop(kind))) => {
                    let (hx, hy) = kind.half_size();
                    Some((p.offset(-hx, -hy, 0), p.offset(hx, hy, 0)))
                }
                Tool::Build(Piece::Furniture(Furniture::Ballista)) => {
                    Some((p.offset(-1, -1, 0), p.offset(1, 1, 0)))
                }
                _ => None,
            },
            _ => None,
        };
        match corners {
            Some((from, to)) => {
                let misfit = view.drag_start.is_none()
                    && view
                        .hover
                        .is_some_and(|p| hud::place_reason(&sim.world, &view, p).is_some());
                let [r, g, b] = match view.tool {
                    _ if misfit => [230, 60, 60],
                    Tool::Dig(kind) => render::dig_color(kind),
                    Tool::Flatten => render::dig_color(DigKind::Floor),
                    Tool::Prioritize | Tool::Activate => [230, 230, 240],
                    Tool::Stockpile(true) => [70, 120, 190],
                    Tool::Farm(true) => [96, 168, 72],
                    Tool::Fertilize(true) => [150, 110, 60],
                    Tool::Soil(true) => [120, 84, 48],
                    Tool::Gather(true) => [232, 112, 168],
                    Tool::Animals(Some(AnimalOrder::Tame)) => [210, 180, 96],
                    Tool::Capture | Tool::Stamp | Tool::FillArea => [200, 200, 120],
                    Tool::Build(piece) => render::piece_color(piece),
                    Tool::Zone(Some(kind)) => render::zone_color(kind),
                    _ => [220, 70, 70],
                };
                sprite.color = Color::srgba_u8(r, g, b, 70);
                if view.iso {
                    boxed.0 = Some((from, to, sprite.color));
                    *visibility = Visibility::Hidden;
                } else {
                    boxed.0 = None;
                    let (x0, y0) = render::tile_center(size, from.x.min(to.x), from.y.min(to.y));
                    let (x1, y1) = render::tile_center(size, from.x.max(to.x), from.y.max(to.y));
                    transform.translation = Vec3::new((x0 + x1) / 2.0, (y0 + y1) / 2.0, 6.0);
                    sprite.custom_size = Some(Vec2::new((x1 - x0).abs() + t, (y0 - y1).abs() + t));
                    *visibility = Visibility::Inherited;
                }
            }
            _ => {
                boxed.0 = None;
                *visibility = Visibility::Hidden;
            }
        }
    }
}

#[derive(Component)]
pub(crate) struct PowerMarker;

#[derive(Component)]
pub(crate) struct OverlaySprite;

/// The image the overlay is painted into, a pixel a tile.
#[derive(Resource)]
pub(crate) struct OverlayArt {
    pub(crate) tint: Handle<Image>,
    /// What was last painted: overlay, level and the tick it was worked out.
    pub(crate) drawn: Option<(overlay::Overlay, i32, u64)>,
}

/// Ticks between repaints of a live overlay.
pub(crate) const OVERLAY_REFRESH: u64 = 10;

pub(crate) fn draw_overlay(
    sim: Res<Sim>,
    view: Res<View>,
    mut art: ResMut<OverlayArt>,
    mut images: ResMut<Assets<Image>>,
    mut sprite: Query<&mut Visibility, With<OverlaySprite>>,
) {
    let shown = view.overlay != overlay::Overlay::Off;
    for mut visibility in &mut sprite {
        *visibility = if shown && !view.iso {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    let key = (view.overlay, view.z, sim.world.tick() / OVERLAY_REFRESH);
    if !shown || view.iso || art.drawn == Some(key) {
        return;
    }
    if let Some(mut image) = images.get_mut(&art.tint)
        && let Some(data) = &mut image.data
    {
        *data = overlay::paint(&sim.world, view.overlay, view.z);
    }
    art.drawn = Some(key);
}

/// Tiles to tint for power, with the share of full speed each gets: every
/// piece while a power piece is being placed, or the network of the
/// machine whose page is open.
pub(crate) fn power_tiles(world: &World, view: &View) -> Vec<(Pos, u8)> {
    let tiles: Vec<Pos> = match (view.tool, view.site_page) {
        (Tool::Build(Piece::Furniture(f)), _) if f.power_role().is_some() => world
            .furniture()
            .iter()
            .filter(|(_, f)| f.power_role().is_some())
            .map(|(&p, _)| p)
            .collect(),
        (_, Some(hud::SitePage::Power(at))) => world.power_net_tiles(at).to_vec(),
        _ => Vec::new(),
    };
    tiles
        .into_iter()
        .filter(|p| p.z == view.z)
        .map(|p| (p, world.power_ratio(p)))
        .collect()
}

pub(crate) fn power_overlay(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    flat: Res<Flat>,
    mut marks: Query<(&mut Transform, &mut Sprite, &mut Visibility), With<PowerMarker>>,
) {
    let world = &sim.world;
    let tiles = power_tiles(world, &view);
    let mut slots = marks.iter_mut();
    for &(p, percent) in &tiles {
        let color = match percent {
            100 => Color::srgba(0.3, 0.8, 0.35, 0.4),
            0 => Color::srgba(0.85, 0.2, 0.2, 0.4),
            _ => Color::srgba(0.9, 0.7, 0.2, 0.4),
        };
        let Vec2 { x, y } = tile_world(&view, world.map(), p);
        if let Some((mut transform, mut sprite, mut visibility)) = slots.next() {
            transform.translation = Vec3::new(x, y, 4.5);
            sprite.color = color;
            mark(&view, &flat, &mut sprite, 1.0);
            *visibility = Visibility::Inherited;
        } else {
            let mut sprite = Sprite::from_color(color, Vec2::splat(TILE as f32));
            mark(&view, &flat, &mut sprite, 1.0);
            commands.spawn((sprite, Transform::from_xyz(x, y, 4.5), PowerMarker));
        }
    }
    for (_, _, mut visibility) in slots {
        *visibility = Visibility::Hidden;
    }
}

/// The words a bar button shows, when they change with the game. Static
/// labels are None: they are set when the button is spawned.
pub(crate) fn bar_label(sim: &Sim, view: &View, action: Action) -> Option<String> {
    let words = bar_words(sim, view, action)?;
    Some(match action {
        Action::Edit(Field::BuildFind)
        | Action::Stamp(suggest::Act::Menu)
        | Action::FixAccept
        | Action::CycleHousing
        | Action::WealthMeter
        | Action::Chip(_) => ui::fit::elide(
            &words,
            shell_spawn::button_width(action, "") - ui::fit::BUTTON_SIDES,
            ui::theme::Size::Body,
        ),
        _ => words,
    })
}

fn bar_words(sim: &Sim, view: &View, action: Action) -> Option<String> {
    let editing = |field, shown: String| {
        if view.editing == Some(field) {
            format!("{}_", view.typed)
        } else {
            shown
        }
    };
    Some(match action {
        Action::PriorityCycle => format!("Priority {} (- / =)", view.priority.level()),
        Action::Undo => "Undo (Ctrl Z)".to_string(),
        Action::CycleSelect => format!("{} (O)", select_name(view.select)),
        Action::ToggleBlueprint => {
            format!(
                "Plan only: {} (B)",
                if view.blueprint { "on" } else { "off" }
            )
        }
        Action::Fix(_) => "Fix".to_string(),
        Action::ToggleSort => format!(
            "Sort: {}",
            if view.attention_sort {
                "attention"
            } else {
                "arrived"
            }
        ),
        Action::OpenMaterials => {
            let names: Vec<_> = view
                .picks_for(view.tool)
                .iter()
                .map(render::material_name)
                .collect();
            if names.is_empty() {
                "Material: any".to_string()
            } else {
                format!("Material: {}", names.join(", "))
            }
        }
        Action::WellUp => format!("Levels up: {}", view.well_up),
        Action::WellDown => format!("Levels down: {}", view.well_down),
        Action::ToggleBrush => {
            format!("Shape: {} (T)", if view.brush { "paint" } else { "box" })
        }
        Action::Edit(Field::Level) => {
            format!("Level {} (G)", editing(Field::Level, view.z.to_string()))
        }
        Action::Edit(Field::Zoom) => format!(
            "Zoom {} (Z)",
            editing(Field::Zoom, format!("{:.0}%", zoom_percent(view.zoom)))
        ),
        Action::TogglePause => {
            format!("{} (Space)", if sim.paused { "Resume" } else { "Pause" })
        }
        Action::Stamp(suggest::Act::Menu) => format!(
            "Stamp: {}",
            view.current_stamp()
                .map_or("none".to_string(), stamps::describe)
        ),
        Action::Speed(_)
        | Action::ZoomIn
        | Action::ZoomOut
        | Action::LevelUp
        | Action::Squad(_)
        | Action::Roles(_)
        | Action::Housing(_)
        | Action::Spells(_)
        | Action::Units(_)
        | Action::Mission(_)
        | Action::Edit(Field::SquadName)
        | Action::Edit(Field::RoleName)
        | Action::Edit(Field::BurrowName)
        | Action::Edit(Field::CitizenFilter)
        | Action::Edit(Field::HelpFilter)
        | Action::Edit(Field::UnitFind)
        | Action::BuildGroup(_)
        | Action::Stamp(_)
        | Action::NextStamp
        | Action::Edit(Field::StampName)
        | Action::Edit(Field::StampRename)
        | Action::TurnLeft
        | Action::TurnRight
        | Action::LevelDown => return None,
        Action::ToggleDoctor => {
            let c = view.selected.and_then(|id| sim.world.citizens().get(id))?;
            format!("[{}] Doctor", if c.doctor { "x" } else { " " })
        }
        Action::WearRing => {
            let id = view.selected?;
            if sim.world.ring_grips(id) {
                "Wrench off the First Star".to_string()
            } else if sim.world.first_star().wearer == Some(id) {
                "Take off the First Star".to_string()
            } else if sim.world.ring_free() {
                "Put on the First Star".to_string()
            } else {
                return None;
            }
        }
        Action::Edit(Field::BuildFind) => format!(
            "Find: {}{}",
            view.find_text(),
            if view.editing == Some(Field::BuildFind) {
                "_"
            } else {
                ""
            }
        ),
        Action::MoreShops => {
            if view.more_shops {
                "Fewer".to_string()
            } else {
                format!("+{} more", extra_shops())
            }
        }
        Action::WealthMeter => hud::wealth_meter(&sim.world),
        Action::Chip(chip) => hud::chip_text(sim, chip),
        Action::Toggle25d => format!("2.5D view: {} (`)", if view.deep { "on" } else { "off" }),
        Action::ToggleIso => format!("Iso view: {} (~)", if view.iso { "on" } else { "off" }),
        Action::CycleOverlay => format!("Overlay: {} (\\)", view.overlay.name()),
        Action::ToggleDebug => {
            format!("Debug: {} (F12)", if view.debug { "on" } else { "off" })
        }
        Action::FixAccept => view
            .fix
            .as_ref()
            .map_or("Accept".to_string(), |f| format!("Accept: {}", f.label)),
        Action::FillMore => format!(
            "More ({} of {})",
            view.fill.shown().len(),
            view.fill.total()
        ),
        Action::CycleHousing => {
            format!("Housing: {}", housing_name(sim.world.housing()))
        }
        Action::Tool(_)
        | Action::Pick(_)
        | Action::Category(_)
        | Action::Panel(_)
        | Action::Hub(_)
        | Action::Menu
        | Action::CloseCard
        | Action::SelectCitizen(_)
        | Action::ToggleFollow
        | Action::WearMagic(..)
        | Action::TakeOffMagic(..)
        | Action::WearJewel(..)
        | Action::TakeOffJewel(..)
        | Action::Cheat(_)
        | Action::ToggleDebugPanel
        | Action::WorkCell(..)
        | Action::WorkCellLower(..)
        | Action::NewBurrow
        | Action::ToggleAlert
        | Action::CycleAlertLevel
        | Action::ToggleAlertAuto
        | Action::PickShelter(_)
        | Action::PickBurrow(_)
        | Action::PickPost(_)
        | Action::OpenPost(_)
        | Action::PickCrime(_)
        | Action::Appoint(..)
        | Action::Dismiss(_)
        | Action::Sentence(..)
        | Action::ToggleAutoJudge
        | Action::JailDays(..)
        | Action::TradeLot(..)
        | Action::TradeClear
        | Action::TradeAccept
        | Action::RefuseDemand
        | Action::RefusePostDemand(_)
        | Action::ToggleBans
        | Action::ToggleLibraryOrders
        | Action::ToggleOwnBooks
        | Action::AutoLevel(..)
        | Action::AutoPreset(_)
        | Action::AutoFavour(..)
        | Action::AutoSetArea(_)
        | Action::AutoClearArea(_)
        | Action::AutoAccept(_)
        | Action::AutoReject(_)
        | Action::AutoAcceptAll
        | Action::AutoUndo(_)
        | Action::CycleDifficulty
        | Action::TogglePauseThreats
        | Action::RemoveBurrow(_)
        | Action::CycleBurrow(_)
        | Action::District(_)
        | Action::PriorityDown
        | Action::PriorityUp
        | Action::RotateStamp
        | Action::MirrorStamp
        | Action::FillFewer
        | Action::FillMost
        | Action::FillAccept
        | Action::FillCancel
        | Action::FixCancel
        | Action::AssignRoom
        | Action::MoreOrders
        | Action::FewerOrders
        | Action::ToggleAllowed
        | Action::MoreKept
        | Action::FewerKept
        | Action::Back
        | Action::ToggleHelp
        | Action::Reclaim
        | Action::Goto(_)
        | Action::QuickSave
        | Action::QuickLoad
        | Action::ToTitle
        | Action::Page(_)
        | Action::CycleOffer
        | Action::CycleEnvoy
        | Action::SendEnvoy
        | Action::Declare(_)
        | Action::MakePeace(_)
        | Action::Terms(..)
        | Action::CardTab(_)
        | Action::ShopTab(_)
        | Action::Shop(..)
        | Action::PickLink(..)
        | Action::Lever(..)
        | Action::Piston(..)
        | Action::Gate(_)
        | Action::TrapReset(_)
        | Action::OpenCage(..)
        | Action::Engine(..)
        | Action::Warehouse(..)
        | Action::Store(..)
        | Action::Farm(..)
        | Action::GiveRoom(..)
        | Action::GiveHall(..)
        | Action::MakeFurniture(_)
        | Action::StampOwner(_)
        | Action::OpenBook(_)
        | Action::History(_)
        | Action::OpenSubject(_)
        | Action::TakeBook(_)
        | Action::ToggleCombatLog
        | Action::AlertPause(_)
        | Action::AlertShown(_)
        | Action::ClearAlert(_)
        | Action::Answer(..)
        | Action::AnswerAll(_)
        | Action::RingAnswer(_)
        | Action::Pan(_)
        | Action::PanAlt(_)
        | Action::LevelKey(_)
        | Action::LevelKeyAlt(_)
        | Action::ZoomKeyIn
        | Action::ZoomKeyOut
        | Action::SpawnCitizen
        | Action::KeysPage
        | Action::Rebind(_)
        | Action::KeysReset
        | Action::KeysDfish
        | Action::NextZoomStep
        | Action::NextTrackpad
        | Action::NextUiScale
        | Action::NextNameTags
        | Action::ToggleOtherPlans
        | Action::ToggleBlood
        | Action::SetOverlay(_)
        | Action::GoLevel(_)
        | Action::ClearFilter
        | Action::SetDifficulty(_)
        | Action::SetSiegeDig(_)
        | Action::SetMaterial(_)
        | Action::PartAny(_)
        | Action::PickOffer(_)
        | Action::PickEnvoy(_)
        | Action::ToggleNewsFilters
        | Action::PrevZoomStep
        | Action::PrevTrackpad
        | Action::PrevUiScale
        | Action::ClearHelpFilter
        | Action::ClearBuildFind
        | Action::FortPhase(_)
        | Action::FortReset
        | Action::FirstPerson
        | Action::PlayAuto
        | Action::PlayOrders
        | Action::PlayPage
        | Action::Link(_) => return None,
    })
}

#[allow(clippy::type_complexity)]
pub(crate) fn hud(
    sim: Res<Sim>,
    view: Res<View>,
    mut top: Query<&mut Text, (With<Hud>, Without<ButtonLabel>, Without<Info>)>,
    mut date: Query<
        &mut Text,
        (
            With<DateLabel>,
            Without<Hud>,
            Without<ButtonLabel>,
            Without<Info>,
        ),
    >,
    mut info: Query<(&mut Text, &ChildOf), (With<Info>, Without<ButtonLabel>, Without<Hud>)>,
    mut boxes: Query<&mut Node>,
    mut labels: Query<(&ButtonLabel, &mut Text), (Without<Hud>, Without<Info>)>,
) {
    for (label, mut text) in &mut labels {
        let Some(s) = bar_label(&sim, &view, label.0) else {
            continue;
        };
        if text.0 != s {
            text.0 = s;
        }
    }

    let set = |text: &mut Text, s: String| {
        if text.0 != s {
            text.0 = s;
        }
    };
    if let Ok(mut text) = top.single_mut() {
        set(&mut text, hud::status_line(&sim));
    }
    if let Ok(mut text) = date.single_mut() {
        set(&mut text, hud::date_label(&sim.world));
    }
    if let Ok((mut text, parent)) = info.single_mut() {
        let s = hud::status_text(&sim.world, &view);
        let display = if s.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        set(&mut text, s);
        if let Ok(mut node) = boxes.get_mut(parent.parent())
            && node.display != display
        {
            node.display = display;
        }
    }
}

/// Fills the box above the dock at the left with the lines about the
/// pointer; it never follows the pointer.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn hover_box(
    windows: Query<&Window>,
    layout: Res<Layout>,
    sim: Res<Sim>,
    view: Res<View>,
    mut boxes: Query<&mut Node, With<HoverBox>>,
    mut panels: Query<&mut Node, (With<HoverPanel>, Without<HoverBox>, Without<HoverLine>)>,
    mut lines: Query<
        (&HoverLine, &mut Text, &mut TextColor, &mut Node),
        (Without<HoverBox>, Without<HoverPanel>),
    >,
    buttons: Query<(&Hovered, &UiButton)>,
    tips: Query<(&Hovered, &ui::render::Tip)>,
) {
    let (Ok(window), Ok(mut node)) = (windows.single(), boxes.single_mut()) else {
        return;
    };
    let tip = tips
        .iter()
        .find(|(h, _)| h.get())
        .map(|(_, t)| t.0.clone())
        .or_else(|| {
            buttons.iter().find_map(|(h, b)| match b.0 {
                Action::FortPhase(i) if h.get() => Some(crate::fort::tip(&sim, &view, i)),
                _ => None,
            })
        });
    let on_meter = buttons
        .iter()
        .any(|(h, b)| h.get() && b.0 == Action::WealthMeter);
    let pointing =
        window.cursor_position().is_some() && (on_meter || tip.is_some() || !view.pointer_on_ui);
    let words = ui::map::hover_words(&sim, &view, tip, on_meter, pointing);
    let about = words.iter().any(|l| !l.text.is_empty());
    let show = about || !hud::status_text(&sim.world, &view).is_empty();
    let panel_display = if about { Display::Flex } else { Display::None };
    if let Ok(mut panel) = panels.single_mut()
        && panel.display != panel_display
    {
        panel.display = panel_display;
    }
    let display = if show { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
    let at = layout.hover;
    let (left, bottom) = (Val::Px(at.x), Val::Px(layout.window.y - at.bottom()));
    if node.left != left {
        node.left = left;
    }
    if node.bottom != bottom {
        node.bottom = bottom;
    }
    if node.max_width != Val::Px(at.w) {
        node.max_width = Val::Px(at.w);
    }
    let tall = Val::Px(layout.hover_room());
    if node.max_height != tall {
        node.max_height = tall;
        node.overflow = Overflow::clip_y();
    }
    for (slot, mut text, mut color, mut line_node) in &mut lines {
        let line = words.get(slot.0);
        let want = line.map_or("", |l| l.text.as_str());
        if text.0 != want {
            text.0 = want.to_string();
        }
        let tone = if line.is_some_and(|l| l.warn) {
            ui::theme::WARN
        } else {
            ui::theme::TEXT
        };
        if color.0 != tone {
            color.0 = tone;
        }
        let display = if want.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if line_node.display != display {
            line_node.display = display;
        }
    }
}

/// Shows the menu while it is open.
pub(crate) fn menu_panel(view: Res<View>, mut panel: Query<&mut Node, With<MenuPanel>>) {
    let display = if view.menu {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panel {
        if node.display != display {
            node.display = display;
        }
    }
}

/// Most preview cells drawn at once, so a huge drag stays cheap.
pub(crate) const MAX_GHOSTS: usize = 4_000;

/// The tiles of a dig drag on level `z` that would leak or flood.
pub(crate) fn wet_digs(
    world: &World,
    kind: DigKind,
    from: Pos,
    to: Pos,
    z: i32,
) -> impl Iterator<Item = Pos> + '_ {
    Area::new(Pos::new(from.x, from.y, z), Pos::new(to.x, to.y, z))
        .clamped(world.map().size())
        .into_iter()
        .flat_map(|a| a.positions())
        .filter(move |&p| {
            world.map().get(p).is_some_and(|t| kind.can_dig(t.shape()))
                && world.dig_would_wet(p, kind)
        })
}

pub(crate) fn stamp_ghosts(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    flat: Res<Flat>,
    mut ghosts: Query<(&mut Transform, &mut Visibility, &mut Sprite), With<StampGhost>>,
) {
    let map = sim.world.map();
    let mut cells = Vec::new();
    let dragged = view
        .current_stamp()
        .zip(view.hover)
        .filter(|_| view.tool == Tool::Stamp && !view.pointer_on_ui)
        .map(|(stamp, hover)| {
            let area = Area::new(view.drag_start.unwrap_or(hover), hover);
            (stamps::stacked(stamp, area), area)
        });
    let mut copies: Vec<(&Stamp, Pos, &[Pos])> = Vec::new();
    if let Some((stamp, area)) = &dragged {
        copies.extend(
            stamps::copies(stamp, *area)
                .into_iter()
                .map(|at| (stamp, at, &[][..])),
        );
    }
    if view.tool == Tool::FillArea {
        copies.extend(
            view.fill
                .shown()
                .iter()
                .map(|c| (&c.stamp, c.at, &c.corridor[..])),
        );
    }
    if let Some(fix) = &view.fix {
        copies.extend(fix.rooms.iter().map(|(stamp, at)| (stamp, *at, &[][..])));
    }
    if let (Tool::Dig(kind), Some(hover), false) = (view.tool, view.hover, view.pointer_on_ui) {
        cells.extend(
            wet_digs(
                &sim.world,
                kind,
                view.drag_start.unwrap_or(hover),
                hover,
                view.z,
            )
            .take(MAX_GHOSTS)
            .map(|p| (p, Color::srgba_u8(230, 60, 60, 110))),
        );
    }
    'copies: for (stamp, at, corridor) in copies {
        let plan = sim.world.plan_stamp(stamp, at);
        for (p, cell) in plan.steps().iter().filter(|(p, _)| p.z == view.z) {
            if cells.len() == MAX_GHOSTS {
                break 'copies;
            }
            let [r, g, b] = match cell.dig {
                _ if plan.refused_at(*p).is_some() => [230, 60, 60],
                _ if cell.furniture.is_some() => render::BED_GHOST,
                None if cell.door => [190, 140, 70],
                None if cell.wall => [150, 150, 150],
                Some(kind) => render::dig_color(kind),
                None if cell.floor => render::dig_color(DigKind::Floor),
                None if cell.stockpile => [70, 120, 190],
                None => cell.zone.map_or([70, 120, 190], render::zone_color),
            };
            cells.push((*p, Color::srgba_u8(r, g, b, 110)));
        }
        for &(p, _) in plan.refused().iter().filter(|(p, _)| p.z == view.z) {
            if !plan.steps().iter().any(|(q, _)| *q == p) {
                cells.push((p, Color::srgba_u8(230, 60, 60, 110)));
            }
        }
        for &p in plan.roofs().iter().filter(|p| p.z == view.z) {
            cells.push((p, Color::srgba_u8(120, 100, 80, 110)));
        }
        let [r, g, b] = render::dig_color(DigKind::Floor);
        for &p in corridor.iter().filter(|p| p.z == view.z) {
            cells.push((p, Color::srgba_u8(r, g, b, 110)));
        }
    }
    if let Some(fix) = &view.fix {
        let [r, g, b] = render::dig_color(DigKind::Floor);
        let digs = fix.digs.iter().map(|&p| (p, [r, g, b]));
        let farms = fix.farms.iter().map(|&p| (p, [90, 160, 70]));
        for (p, [r, g, b]) in digs.chain(farms).filter(|(p, _)| p.z == view.z) {
            cells.push((p, Color::srgba_u8(r, g, b, 110)));
        }
    }
    let mut shown = 0;
    for (mut transform, mut visibility, mut sprite) in &mut ghosts {
        match cells.get(shown) {
            Some(&(p, color)) => {
                let Vec2 { x, y } = tile_world(&view, map, p);
                transform.translation = Vec3::new(x, y, 7.0);
                sprite.color = color;
                mark(&view, &flat, &mut sprite, 1.0);
                *visibility = Visibility::Inherited;
                shown += 1;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
    for &(p, color) in &cells[shown..] {
        let Vec2 { x, y } = tile_world(&view, map, p);
        let mut sprite = Sprite::from_color(color, Vec2::splat(TILE as f32));
        mark(&view, &flat, &mut sprite, 1.0);
        commands.spawn((sprite, Transform::from_xyz(x, y, 7.0), StampGhost));
    }
}

/// Packs the fill-area box again when the box or the stamp changed.
pub(crate) fn refresh_fill(sim: Res<Sim>, mut view: ResMut<View>) {
    let view = &mut *view;
    if view.tool != Tool::FillArea || view.fill.area.is_none() {
        return;
    }
    let stamp = view.stamps.get(view.stamp);
    let no_room = !view.fill.refresh(&sim.world, stamp);
    if no_room && view.status.is_none() {
        view.status = Some("No room for that stamp in the box".into());
    }
}

/// Shows only the buttons that apply now, and hides rows left empty.
pub(crate) fn toolbar(
    view: Res<View>,
    sim: Res<Sim>,
    mut buttons: Query<(&UiButton, &mut Node), Without<ButtonRow>>,
    mut rows: Query<(&ButtonRow, &mut Node), Without<UiButton>>,
) {
    let display = |on: bool| if on { Display::Flex } else { Display::None };
    for (button, mut node) in &mut buttons {
        let d = display(view.shown(&sim.world, button.0));
        if node.display != d {
            node.display = d;
        }
    }
    for (row, mut node) in &mut rows {
        let d = display(row.0.iter().any(|&a| view.shown(&sim.world, a)));
        if node.display != d {
            node.display = d;
        }
    }
}

/// Keeps the burrow the tools paint real: the one picked while it exists,
/// else the newest, else none.
pub(crate) fn keep_burrow(sim: Res<Sim>, mut view: ResMut<View>) {
    view.roles.keep_bulk(&sim.world);
    let now = current_burrow(&sim.world, view.burrow);
    if view.burrow != now {
        view.burrow = now;
    }
}

/// Opens the trade panel the moment a caravan can be traded with.
pub(crate) fn open_trade(sim: Res<Sim>, mut view: ResMut<View>, mut was: Local<bool>) {
    let now = sim.world.trade_open();
    if now && !*was {
        view.panel = Some(Panel::Trade);
    }
    *was = now;
}

/// The history's own place and the panel's scrollbar, kept the same.
pub(crate) fn history_scroll(
    sim: Res<Sim>,
    mut view: ResMut<View>,
    mut list: Query<&mut scroll::Scroll, With<SideList>>,
    mut last: Local<usize>,
) {
    let Ok(mut list) = list.single_mut() else {
        return;
    };
    if view.panel != Some(Panel::History) || view.site_page.is_some() || list.measured {
        return;
    }
    let names = legends::names_of_world(&sim.world);
    legends::sync(&mut list, &mut view.legends, &names, true, &mut last);
}

/// Reads the world for the Needs panel while it is open, not every frame.
pub(crate) fn refresh_needs(sim: Res<Sim>, mut view: ResMut<View>) {
    if view.panel != Some(Panel::Needs) {
        return;
    }
    let tick = sim.world.tick();
    if view.needs.as_ref().is_none_or(|s| s.stale(tick)) {
        view.needs = Some(planner::Snapshot::take(&sim.world));
    }
}

/// Rebuilds the side panel when what it says changes. The list keeps its
/// place through that, and starts at the top when the title line changes.
pub(crate) fn side_panel(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    layout: Res<ui::shell::Layout>,
    mut shown: Local<(ui::render::Shown, Option<String>)>,
    mut panel: Query<&mut Node, With<SidePanel>>,
    mut list: Query<(Entity, &mut scroll::Scroll, &mut ScrollPosition), With<SideList>>,
) {
    let (Ok(mut node), Ok((entity, mut bar, mut position))) =
        (panel.single_mut(), list.single_mut())
    else {
        return;
    };
    let reading = view.panel == Some(Panel::History) && view.site_page.is_none();
    if reading == bar.measured {
        *bar = if reading {
            legends::row_scroll()
        } else {
            scroll::Scroll::pixels()
        };
        position.0 = Vec2::ZERO;
    }
    let tints = if reading {
        history_tints(&sim.world, &view)
    } else if view.panel == Some(Panel::Needs) {
        planner::tints(view.needs.as_ref())
    } else {
        Vec::new()
    };
    let history_hidden = view.panel == Some(Panel::History) && view.site_page.is_some();
    let page = if history_hidden {
        ui::Page::default()
    } else {
        side_page(&sim, &view).tinted(&tints)
    };
    let title = page.title();
    if title != shown.1 {
        bar.bar.move_to(0.0);
    }
    let display = if page.blocks.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if node.display != display {
        node.display = display;
    }
    let view = ui::render::View {
        offset: position.0.y,
        height: layout.hub.h,
    };
    ui::render::sync(
        &mut commands,
        entity,
        &mut shown.0,
        page.lines_in(layout.hub_room()),
        reading,
        Some(view),
    );
    shown.1 = title;
}

/// Keeps Bevy's UI scale at the player's UI size setting.
pub(crate) fn apply_ui_scale(
    view: Option<Res<View>>,
    screen: Res<State<Screen>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut scale: ResMut<UiScale>,
) {
    let Some(view) = view else {
        return;
    };
    let mut want = view.feel.ui_factor();
    if let Ok(window) = windows.single() {
        let size = Vec2::new(window.width(), window.height());
        want = if *screen.get() == Screen::Playing {
            ui::screen::play_scale(size, want)
        } else {
            ui::screen::fit_scale(size, want)
        };
    }
    if scale.0 != want {
        scale.0 = want;
    }
}

#[cfg(test)]
mod monster_tests {
    use super::*;

    #[test]
    fn a_megabeast_takes_the_kind_of_its_lore_beast() {
        let beast = |kind| sim::Megabeast {
            name: "B".to_string(),
            kind,
            lair: (0, 0),
            woke: 0,
            kills: 0,
            slain: None,
            layer: 0,
            freed: None,
        };
        let lore = [beast(sim::BeastKind::Roc), beast(sim::BeastKind::Titan)];
        assert_eq!(
            lore_kind(&lore, sim::MonsterBreed::Megabeast(0)),
            sim::BeastKind::Roc
        );
        assert_eq!(
            lore_kind(&lore, sim::MonsterBreed::Megabeast(1)),
            sim::BeastKind::Titan
        );
    }
}

#[cfg(test)]
mod coin_tests {
    use super::*;
    use crate::render::{Art, Baked, Pose};

    #[test]
    fn who_carries_coins_shows_their_metal() {
        let sim = crate::fps::coin_shots::hall();
        let mut metals = Vec::new();
        for (id, c) in sim.world.citizens().iter() {
            let load = c.haul.filter(|h| h.carrying).map(|h| h.material);
            let coins = load.filter(|&m| material::is_coins(m));
            let look = citizen_look_now(&sim.world, id, c);
            assert_eq!(look.heap, coins.map(material::class));
            let Some(metal) = look.heap else {
                continue;
            };
            metals.push(metal);
            let plain = CitizenLook { heap: None, ..look };
            let art = Baked::new();
            let with = art.citizen_frames(look, Pose::Carry);
            let without = art.citizen_frames(plain, Pose::Carry);
            assert_ne!(with, without);
        }
        metals.sort();
        metals.dedup();
        assert!(metals.len() >= 2, "{metals:?}");
    }
}

#[cfg(test)]
mod ash_tests {
    use super::*;

    #[test]
    fn a_load_of_ash_shows_in_the_crate() {
        for ash in (0..material::ASHES).map(material::ash_of) {
            assert_eq!(heaped(ash), Some(ash));
        }
        assert_eq!(heaped(material::STONE), None);
    }
}

#[cfg(test)]
mod body_tests {
    use super::*;
    use crate::fps::tomb_shots::hall;
    use crate::tests::test_view;
    use sim::PersonId;

    fn sprites(app: &mut App) -> Vec<(PersonId, Pos, Vec3)> {
        let world = app.world_mut();
        world
            .query::<(&BodySprite, &Glide, &Transform)>()
            .iter(world)
            .map(|(b, g, t)| (b.0, g.tile(), t.translation))
            .collect()
    }

    #[test]
    fn strangers_lie_in_sacking_then_as_bones_and_the_own_dead_in_linen() {
        let world = crate::fps::body_shots::hall().world;
        let mut shrouds = [0; 3];
        for &who in world.remains().keys() {
            let look = body_look(&world, who, sim::Looks::default());
            let (slot, want) = if world.only_bones(who) {
                (0, render::Shroud::Bones)
            } else if world.is_stranger(who) {
                (1, render::Shroud::Sacking)
            } else {
                (2, render::Shroud::Linen)
            };
            shrouds[slot] += 1;
            assert_eq!(look.shroud, want);
        }
        assert!(shrouds.iter().all(|&n| n >= 3), "{shrouds:?}");
    }

    #[test]
    fn a_pit_fills_up_as_it_is_used() {
        let world = crate::fps::body_shots::hall().world;
        let pit = world
            .zones()
            .iter()
            .map(|(_, zone)| zone.area)
            .find(|a| a.positions().count() == crate::fps::body_shots::HELD.len())
            .expect("the row of pits");
        let marks = level_decor(&world, pit.min().z, false);
        let (sx, _, _) = world.map().size();
        let shown: Vec<_> = (pit.positions().zip(crate::fps::body_shots::HELD))
            .map(|(p, held)| {
                assert_eq!(world.pits().get(&p).map_or(0, Vec::len), held);
                marks[(p.y * sx + p.x) as usize].part
            })
            .collect();
        for (part, held) in shown.iter().zip(crate::fps::body_shots::HELD) {
            assert_eq!(*part, Some(render::shapes::Part::pit(held)));
        }
        assert_ne!(shown[0], shown[1]);
        assert_ne!(shown[2], shown[4]);
    }

    #[test]
    fn a_body_lies_where_it_is_or_goes_with_its_bearer_until_the_burial() {
        let sim = hall();
        let world = &sim.world;
        let (&carried, trip) = world
            .remains()
            .iter()
            .find_map(|(who, r)| Some((who, r.trip.filter(|t| t.lifted)?)))
            .expect("someone is carried");
        let lying: BTreeMap<PersonId, Pos> = world
            .remains()
            .iter()
            .filter(|&(&who, _)| who != carried)
            .map(|(&who, r)| (who, r.pos))
            .collect();
        assert_eq!(lying.len(), 5);
        let mut view = test_view();
        view.z = trip.to.z;
        let mut app = App::new();
        app.insert_resource(Looks {
            people: crate::people_art::PeopleArt::new(Box::new(render::Baked::new())),
            animals: Vec::new(),
            monsters: HashMap::new(),
            layouts: default(),
        })
        .init_resource::<Assets<Image>>()
        .insert_resource(sim)
        .insert_resource(view)
        .add_systems(Update, (sync_citizens, sync_bodies).chain());
        app.update();
        let drawn = sprites(&mut app);
        assert_eq!(drawn.len(), 6);
        for (who, tile, _) in &drawn {
            let world = &app.world().resource::<Sim>().world;
            let want = lying
                .get(who)
                .copied()
                .unwrap_or_else(|| world.citizens().get(trip.by).expect("live").pos);
            assert_eq!(*tile, want);
        }
        let world = app.world_mut();
        let bearer = world
            .query::<(&CitizenSprite, &Transform)>()
            .iter(world)
            .find(|(s, _)| s.0 == trip.by)
            .expect("drawn")
            .1
            .translation;
        let body = drawn.iter().find(|(who, ..)| *who == carried).unwrap().2;
        assert!(body.z > bearer.z, "in front of whoever carries it");
        assert!(body.truncate().distance(bearer.truncate()) < TILE as f32);

        let world = &mut app.world_mut().resource_mut::<Sim>().world;
        for _ in 0..3000 {
            if world.remains().is_empty() {
                break;
            }
            world.step();
        }
        assert!(world.remains().is_empty(), "all are buried");
        app.update();
        assert!(sprites(&mut app).is_empty());
    }

    #[test]
    fn a_body_keeps_the_looks_of_the_person() {
        let mut sim = hall();
        let world = &mut sim.world;
        let (id, c) = world.citizens().iter().last().expect("someone lives");
        let (who, at) = (c.person.expect("somebody"), c.pos);
        let looks = sim::Looks::of(world.people(), who);
        let alive = citizen_look(world, id, c, looks);
        world.die_for_tests(id, at);
        let dead = body_look(world, who, sim::Looks::of(world.people(), who));
        assert_eq!(dead.looks, alive.looks);
        assert_eq!((dead.folk, dead.sex), (alive.folk, alive.sex));
        assert_eq!(dead.outfit, alive.outfit);
    }

    #[test]
    fn a_coat_shows_while_the_winter_set_is_on_and_has_days_left() {
        let sim = hall();
        let world = &sim.world;
        let (id, c) = world.citizens().iter().last().expect("someone lives");
        let mut c = c.clone();
        let winter = |c: &sim::Citizen| citizen_look_now(world, id, c).winter;
        c.clothes = 9;
        c.sets.winter_on = false;
        assert!(!winter(&c));
        c.sets.winter_on = true;
        assert!(winter(&c));
        c.clothes = 0;
        assert!(!winter(&c), "worn through");
    }

    #[test]
    fn a_hover_says_who_lies_there_and_when_they_died() {
        let sim = hall();
        let world = &sim.world;
        let mut view = test_view();
        let mut says = |p: Pos, what: &str, who: PersonId| {
            view.hover = Some(p);
            view.z = p.z;
            let person = world.people().get(who);
            let (year, _) = person.gone.expect("dead");
            let want = format!("{what}{} (died in year {year})", person.name());
            let text = crate::hud::hover_text(&sim, &view);
            assert!(text.contains(&want), "{want} in {text}");
            assert!(!text.contains("unused"), "{text}");
        };
        let (mut graves, mut coffins) = (0, 0);
        for (&p, &who) in world.graves() {
            if world.furniture().get(&p) == Some(&sim::Furniture::Coffin) {
                says(p, "Final resting place of ", who);
                coffins += 1;
            } else {
                says(p, "Final resting place of ", who);
                graves += 1;
            }
        }
        assert!(graves > 0 && coffins > 0);
        for (&who, r) in world.remains().iter().filter(|(_, r)| r.trip.is_none()) {
            says(r.pos, "Body of ", who);
        }
    }

    #[test]
    fn a_taken_tomb_tile_is_marked_and_a_free_one_is_not() {
        let sim = hall();
        let world = &sim.world;
        let (sx, ..) = world.map().size();
        let (&grave, _) = world.graves().iter().next().expect("one");
        let decor = level_decor(world, grave.z, true);
        let on = |p: Pos| &decor[(p.y * sx + p.x) as usize];
        for &p in world.graves().keys() {
            assert!(on(p).part.is_some(), "{p:?}");
            let shut = on(p).piece == Some(sim::Furniture::Coffin);
            assert_eq!(on(p).part, Some(render::shapes::Part::grave(shut)));
        }
        let free = Pos::new(32, 12, grave.z);
        assert_eq!(world.buried_at(free), None);
        assert!(on(free).part.is_none());
    }
}
