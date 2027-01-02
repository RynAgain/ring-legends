//! The isometric view in the game: chunks baked once per level and turn
//! and drawn as one mesh each, a quad per tile piece at that piece's depth,
//! so the depth buffer sorts them with the creatures. The top-down view is
//! untouched and stays the default.

use super::*;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::sprite_render::AlphaMode2d;
use render::iso::{self, Frame, Stamps};
use water_draw::{Above, Pools};

/// The top-down chunk sprites, hidden while the iso view is on.
#[derive(Component)]
pub(crate) struct TopDown;

/// The mesh of one chunk's level: its blocks and standing trees.
#[derive(Component)]
pub(crate) struct IsoPiece;

type Chunk = (i32, i32, i32);

/// The map versions and the count of commands applied: burrows, say, move
/// no version of their own, and a paused game moves no tick.
type Versions = ([u64; 12], u64);

/// Map versions, the view level and turn, and the chunks on screen and
/// just off it, as last drawn.
type Drawn = (Versions, i32, u8, Vec<Chunk>, Vec<Chunk>);

/// Levels whose marks one pass works out again after a change, the view
/// level first; the others keep their last marks until their turn.
const STALE_LEVELS: usize = 2;
/// Ticks after which marks are worked out again with no version moved: a
/// trap rearming or a lever thrown moves none.
const STALE_TICKS: u64 = 10;
/// Layers off screen baked ahead of the camera in one pass. Layers on
/// screen are never held back.
const AHEAD_BAKES: usize = 4;
/// World pixels past the window that are baked ahead, and that are kept
/// once baked, at zoom 1 and in; both grow with the zoom.
const AHEAD: f32 = 256.0;
const KEEP: f32 = 512.0;

/// One level's marks, as last worked out.
struct Level {
    versions: Versions,
    tick: u64,
    marks: Vec<render::Decor>,
    /// For each chunk, row by row: moves when its marks do.
    changed: Vec<u64>,
}

/// What a layer was last checked against: the map version, the view level
/// and its chunk's marks.
type Seen = (u64, i32, u64);

/// A chunk's level, baked.
struct Baked {
    seen: Seen,
    hash: u64,
    rot: u8,
    fade: f32,
    year: Year,
    bytes: usize,
    pieces: usize,
    /// Itself at a later time of the year, as far as it is baked.
    next: Option<(Year, Box<iso::Bake>)>,
    /// The mesh and its material, if the layer has anything to show.
    quads: Option<(Entity, Look)>,
}

/// What a layer's mesh is drawn with.
enum Look {
    Still(Handle<ColorMaterial>),
    /// With moving water in it.
    Water(Handle<Above>),
}

/// What the last pass did, for the debug line and the tests.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Stats {
    /// Layers baked by the last pass, and how long that took.
    pub(crate) baked: usize,
    pub(crate) millis: f32,
    /// Layers it compared with the map, and levels it worked out marks for.
    pub(crate) looked: usize,
    pub(crate) marked: usize,
    /// Layers held, their pieces, and their bytes of image.
    pub(crate) layers: usize,
    pub(crate) pieces: usize,
    pub(crate) bytes: usize,
}

#[derive(Resource, Default)]
pub(crate) struct IsoArt {
    stamps: Option<Stamps>,
    layers: HashMap<Chunk, Baked>,
    drawn: Option<Drawn>,
    year: Year,
    /// The colony all of this was made from.
    era: u64,
    /// The map version and its column tops.
    tops: Option<(u64, Vec<i32>)>,
    marks: HashMap<i32, Level>,
    /// Counts changes of a chunk's marks.
    changes: u64,
    /// Some level or some layer off screen is still to be brought up.
    behind: bool,
    pub(crate) stats: Stats,
}

impl IsoArt {
    /// Despawns every mesh and forgets everything baked from the map.
    fn clear(&mut self, commands: &mut Commands) {
        for (_, baked) in self.layers.drain() {
            if let Some((e, _)) = baked.quads {
                commands.entity(e).despawn();
            }
        }
        self.drawn = None;
        self.tops = None;
        self.marks.clear();
        self.behind = false;
        self.stats = Stats::default();
    }

    /// Works out the marks of level `z`, noting which chunks they changed in.
    fn mark_level(&mut self, sim: &Sim, view: &View, versions: Versions, z: i32) {
        let size = sim.world.map().size();
        let marks = level_decor(&sim.world, z, view.feel.other_plans == 1);
        let chunks = ((size.0 / CHUNK) * (size.1 / CHUNK)) as usize;
        let mut changed = match self.marks.remove(&z) {
            Some(old) => {
                let mut changed = old.changed;
                for (i, at) in changed.iter_mut().enumerate() {
                    let (cx, cy) = (i as i32 % (size.0 / CHUNK), i as i32 / (size.0 / CHUNK));
                    let same = (0..CHUNK).all(|y| {
                        let from = (((cy * CHUNK) + y) * size.0 + cx * CHUNK) as usize;
                        let row = from..from + CHUNK as usize;
                        old.marks[row.clone()] == marks[row]
                    });
                    if !same {
                        self.changes += 1;
                        *at = self.changes;
                    }
                }
                changed
            }
            None => Vec::new(),
        };
        if changed.len() != chunks {
            self.changes += 1;
            changed = vec![self.changes; chunks];
        }
        self.marks.insert(
            z,
            Level {
                versions,
                tick: sim.world.tick(),
                marks,
                changed,
            },
        );
        self.stats.marked += 1;
    }
}

/// A world point as a point of the map in tiles, for a top-down view or
/// an iso view turned `rot` with the floor `up` pixels above level 0.
pub(crate) fn tile_of(
    (iso, rot): (bool, u8),
    size: (i32, i32, i32),
    at: Vec2,
    up: f32,
) -> (f32, f32) {
    if iso {
        Frame::new(rot, (size.0, size.1)).ground((at.x, at.y), up)
    } else {
        let (w, h) = ((size.0 * TILE) as f32, (size.1 * TILE) as f32);
        (
            (at.x + w / 2.0) / TILE as f32,
            (h / 2.0 - at.y) / TILE as f32,
        )
    }
}

/// The inverse of [`tile_of`].
pub(crate) fn world_of(
    (iso, rot): (bool, u8),
    size: (i32, i32, i32),
    (tx, ty): (f32, f32),
    up: f32,
) -> Vec2 {
    if iso {
        let (x, y) = Frame::new(rot, (size.0, size.1)).screen((tx, ty), up);
        Vec2::new(x, y)
    } else {
        let (w, h) = ((size.0 * TILE) as f32, (size.1 * TILE) as f32);
        Vec2::new(tx * TILE as f32 - w / 2.0, h / 2.0 - ty * TILE as f32)
    }
}

/// Pixels above level 0 of the floor of the viewed level.
fn level_up(z: i32) -> f32 {
    iso::feet(Shape::Floor, z) as f32
}

/// The tile under a world point on the viewed level, if on the map.
pub(crate) fn pick(view: &View, size: (i32, i32, i32), at: Vec2) -> Option<(i32, i32)> {
    if !view.iso {
        return render::tile_at(size, at.x, at.y);
    }
    let (x, y) = tile_of((true, view.rot), size, at, level_up(view.z));
    let (x, y) = (x.floor() as i32, y.floor() as i32);
    ((0..size.0).contains(&x) && (0..size.1).contains(&y)).then_some((x, y))
}

/// The middle of the floor of `p` as the view shows it.
pub(crate) fn tile_world(view: &View, map: &Map, p: Pos) -> Vec2 {
    let up = if view.iso {
        match map.get(p).map(|t| t.shape()) {
            Some(Shape::Wall) => ((p.z + 1) * iso::Z) as f32,
            shape => iso::feet(shape.unwrap_or(Shape::Open), p.z) as f32,
        }
    } else {
        0.0
    };
    world_of(
        (view.iso, view.rot),
        map.size(),
        (p.x as f32 + 0.5, p.y as f32 + 0.5),
        up,
    )
}

/// Where a creature drawn at the top-down point `at` (and depth `at.z`)
/// on level `z` shows in the view, with a sprite `side` pixels tall. In
/// the top-down view that is where it already is.
pub(crate) fn placed(view: &View, map: &Map, at: Vec3, z: i32, side: f32) -> Vec3 {
    if !view.iso {
        return at;
    }
    let size = map.size();
    let (tx, ty) = tile_of((false, 0), size, at.truncate(), 0.0);
    let shape = map
        .get(Pos::new(tx.floor() as i32, ty.floor() as i32, z))
        .map_or(Shape::Open, |t| t.shape());
    let frame = Frame::new(view.rot, (size.0, size.1));
    let (x, y) = frame.screen((tx, ty), iso::feet(shape, z) as f32);
    Vec3::new(
        x,
        y + side * GROW / 2.0 - 3.0,
        frame.layer(frame.creature_depth((tx, ty), z), size.2),
    )
}

/// How much larger creatures are drawn in the iso view, where a tile is
/// only 32 pixels tall and a creature would be lost among the blocks.
pub(crate) const GROW: f32 = 1.4;

/// Scales creature sprites for the view.
#[allow(clippy::type_complexity)]
pub(crate) fn grow(
    view: Res<View>,
    mut sprites: Query<
        &mut Transform,
        Or<(
            With<CitizenSprite>,
            With<AnimalSprite>,
            With<RaiderSprite>,
            With<MonsterSprite>,
            With<BodySprite>,
        )>,
    >,
) {
    let scale = Vec3::splat(if view.iso { GROW } else { 1.0 });
    for mut t in &mut sprites {
        if t.scale != scale {
            t.scale = scale;
        }
    }
}

/// The levels drawn under view level `z`, deepest first.
fn levels(z: i32) -> std::ops::RangeInclusive<i32> {
    (z - iso::DEPTH).max(0)..=z
}

/// Whether anything of chunk `(cx, cy)` on level `z` can show in `window`
/// (left, bottom, right, top, in world units).
fn on_screen(frame: Frame, (cx, cy): (i32, i32), z: i32, window: Option<[f32; 4]>) -> bool {
    let Some([l, b, r, t]) = window else {
        return true;
    };
    let (x0, y0) = (cx * CHUNK, cy * CHUNK);
    let corners = [
        (x0, y0),
        (x0 + CHUNK, y0),
        (x0, y0 + CHUNK),
        (x0 + CHUNK, y0 + CHUNK),
    ]
    .map(|(x, y)| frame.screen((x as f32, y as f32), 0.0));
    let xs = corners.map(|c| c.0);
    let ys = corners.map(|c| c.1);
    let low = xs.into_iter().fold(f32::MAX, f32::min);
    let high = xs.into_iter().fold(f32::MIN, f32::max);
    let (bottom, top) = (
        ys.into_iter().fold(f32::MAX, f32::min) + (z * iso::Z) as f32,
        ys.into_iter().fold(f32::MIN, f32::max) + (z * iso::Z) as f32,
    );
    let margin = 96.0;
    low - margin < r && high + margin > l && bottom - margin < t && top + iso::Z as f32 + margin > b
}

/// How far in front and behind the camera sees. Neighbouring levels are
/// under 0.0001 apart in depth, which the default range of 1000 cannot tell
/// apart in the depth buffer.
const DEPTH_RANGE: f32 = 100.0;

/// Keeps the middle of the screen on the same tile when the view turns or
/// switches between top-down and iso.
pub(crate) fn iso_camera(
    sim: Res<Sim>,
    view: Res<View>,
    mut was: Local<Option<(bool, u8)>>,
    mut camera: Query<&mut Transform, With<MainCamera>>,
    mut projection: Query<&mut Projection, With<MainCamera>>,
) {
    for mut p in &mut projection {
        if matches!(p.as_ref(), Projection::Orthographic(o) if o.far != DEPTH_RANGE)
            && let Projection::Orthographic(o) = p.as_mut()
        {
            (o.near, o.far) = (-DEPTH_RANGE, DEPTH_RANGE);
        }
    }
    let now = (view.iso, if view.iso { view.rot } else { 0 });
    let before = was.replace(now).unwrap_or(now);
    if before == now {
        return;
    }
    let Ok(mut transform) = camera.single_mut() else {
        return;
    };
    let size = sim.world.map().size();
    let up = |iso| if iso { level_up(view.z) } else { 0.0 };
    let tile = tile_of(before, size, transform.translation.truncate(), up(before.0));
    let at = world_of(now, size, tile, up(now.0));
    transform.translation.x = at.x;
    transform.translation.y = at.y;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn draw_iso(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut map_art: ResMut<MapArt>,
    mut art: ResMut<IsoArt>,
    mut images: ResMut<Assets<Image>>,
    windows: Query<&Window>,
    camera: Query<(&Transform, &Projection), With<MainCamera>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
    mut top: Query<(&mut Visibility, Has<water_draw::Under>), With<TopDown>>,
    mut water: Pools,
) {
    for (mut v, under) in &mut top {
        let shown = if view.iso || under {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *v != shown {
            *v = shown;
        }
    }
    let art = &mut *art;
    if !view.iso {
        if art.drawn.is_some() {
            art.clear(&mut commands);
        }
        return;
    }
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };
    if art.era != sim.era {
        art.clear(&mut commands);
        art.era = sim.era;
    }
    let world = &sim.world;
    let map = world.map();
    let size = map.size();
    let frame = Frame::new(view.rot, (size.0, size.1));
    let window = (|| {
        let (t, p) = camera.single().ok()?;
        let Projection::Orthographic(o) = p else {
            return None;
        };
        let half = windows.single().ok()?.size() / 2.0 * o.scale;
        let c = t.translation.truncate();
        Some((
            [c.x - half.x, c.y - half.y, c.x + half.x, c.y + half.y],
            o.scale.max(1.0),
        ))
    })();
    let grown = |by: f32| {
        window.map(|([l, b, r, t], zoom)| {
            let by = by * zoom;
            [l - by, b - by, r + by, t + by]
        })
    };
    let (screen, around, kept) = (grown(0.0), grown(AHEAD), grown(KEEP));
    let (mut near, mut ahead) = (Vec::new(), Vec::new());
    for z in levels(view.z) {
        for cy in 0..size.1 / CHUNK {
            for cx in 0..size.0 / CHUNK {
                if on_screen(frame, (cx, cy), z, screen) {
                    near.push((cx, cy, z));
                } else if on_screen(frame, (cx, cy), z, around) {
                    ahead.push((cx, cy, z));
                }
            }
        }
    }
    let versions = (map_versions(&sim, &view), world.commands_applied());
    let tick = world.tick();
    let due = art.marks.values().any(|l| tick >= l.tick + STALE_TICKS);
    let key = (versions, view.z, view.rot, near, ahead);
    let year = map_art.turn(&sim, &view);
    let same = art.drawn.as_ref() == Some(&key) && art.year == year;
    if same && !art.behind && !due {
        return;
    }
    art.year = year;
    let (near, ahead) = (&key.3, &key.4);
    let px = map_art.art.px();
    if !art.stamps.as_ref().is_some_and(|s| s.matches(view.rot, px)) {
        art.stamps = Some(Stamps::new(view.rot, px));
    }
    art.stats = Stats::default();
    let gone: Vec<_> = art
        .layers
        .iter()
        .filter(|&(&(cx, cy, z), b)| {
            b.rot != view.rot
                || !levels(view.z).contains(&z)
                || !on_screen(frame, (cx, cy), z, kept)
        })
        .map(|(&k, _)| k)
        .collect();
    for k in gone {
        if let Some((e, _)) = art.layers.remove(&k).and_then(|old| old.quads) {
            commands.entity(e).despawn();
        }
    }
    let used: std::collections::BTreeSet<i32> =
        near.iter().chain(ahead).map(|&(_, _, z)| z).collect();
    art.marks.retain(|z, _| used.contains(z));
    let mut stale: Vec<_> = art
        .marks
        .iter()
        .filter(|(_, l)| l.versions != versions || tick >= l.tick + STALE_TICKS)
        .map(|(&z, l)| (z != view.z, l.versions == versions, l.tick, z))
        .collect();
    stale.sort_unstable();
    for &(.., z) in stale.iter().take(STALE_LEVELS) {
        art.mark_level(&sim, &view, versions, z);
    }
    art.behind = stale.iter().skip(STALE_LEVELS).any(|&(_, same, ..)| !same);
    let mut spent = std::time::Duration::ZERO;
    let started = std::time::Instant::now();
    let more = || started.elapsed() < TURN_BUDGET;
    let mut early = 0;
    let wanted = near.iter().map(|&k| (k, false));
    for (key, off) in wanted.chain(ahead.iter().map(|&k| (k, true))) {
        let (cx, cy, z) = key;
        if !art.marks.contains_key(&z) {
            art.mark_level(&sim, &view, versions, z);
        }
        let level = &art.marks[&z];
        let seen = (
            map.version(),
            view.z,
            level.changed[(cy * (size.0 / CHUNK) + cx) as usize],
        );
        let old = art.layers.get(&key);
        let (read, turned) = old.map_or((false, false), |b| (b.seen == seen, b.year != year));
        if read && !turned {
            continue;
        }
        if read && !more() {
            art.behind = true;
            continue;
        }
        if off && early >= AHEAD_BAKES {
            art.behind = true;
            continue;
        }
        if art.tops.as_ref().is_none_or(|t| t.0 != map.version()) {
            art.tops = Some((map.version(), iso::column_tops(map)));
        }
        let tops = &art.tops.as_ref().expect("tops were just made").1;
        let fade = iso::fade(view.z, z);
        let hash = iso::layer_hash(map, tops, &level.marks, (cx, cy), (z, view.z));
        art.stats.looked += 1;
        // The old picture will do until the new one is whole.
        let (mut next, mut waits) = (None, false);
        if let Some(b) = art.layers.get_mut(&key)
            && b.hash == hash
        {
            b.seen = seen;
            if b.fade != fade {
                b.fade = fade;
                match &b.quads {
                    Some((_, Look::Still(handle))) => {
                        if let Some(mut material) = materials.get_mut(handle) {
                            material.color = Color::srgb(fade, fade, fade);
                        }
                    }
                    Some((_, Look::Water(sheet))) => water.light(sheet, fade),
                    None => {}
                }
            }
            if !turned || b.pieces == 0 || !iso::outdoors(tops, size, (cx, cy), z) {
                b.year = year;
                continue;
            }
            waits = true;
            next = b.next.take_if(|(at, _)| *at == year);
        }
        early += usize::from(off);
        let baking = std::time::Instant::now();
        let (_, mut bake) = next.unwrap_or_else(|| {
            (
                year,
                Box::new(iso::Bake::new((cx, cy), (z, view.z), water.ready())),
            )
        });
        let layer = bake.on(
            &*map_art.art,
            map,
            &level.marks,
            art.stamps.as_ref().expect("stamps were just made"),
            frame,
            || !waits || more(),
        );
        spent += baking.elapsed();
        let Some(layer) = layer else {
            if let Some(b) = art.layers.get_mut(&key) {
                b.next = Some((year, bake));
            }
            art.behind = true;
            continue;
        };
        if let Some((e, _)) = art.layers.remove(&key).and_then(|old| old.quads) {
            commands.entity(e).despawn();
        }
        art.stats.baked += 1;
        let bytes = layer.bytes();
        let image = (!layer.pieces.is_empty()).then(|| {
            let mut image = Image::new(
                Extent3d {
                    width: layer.w as u32,
                    height: layer.h as u32,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                layer.rgba.clone(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            image.sampler = ImageSampler::nearest();
            images.add(image)
        });
        let quads = image.map(|texture| {
            let mesh = meshes.add(quad_mesh(&layer, frame, size.2));
            let mut quads = commands.spawn((Mesh2d(mesh), Transform::default(), IsoPiece));
            let turned = (true, view.rot);
            let level = (level_up(z), fade);
            if layer.water
                && let Some(sheet) = water.sheet(texture.clone(), turned, size, level)
            {
                quads.insert(MeshMaterial2d(sheet.clone()));
                return (quads.id(), Look::Water(sheet));
            }
            let material = materials.add(ColorMaterial {
                color: Color::srgb(fade, fade, fade),
                // Art is wholly clear or wholly solid; masked meshes write
                // depth, which sorts them against each other and the sprites.
                alpha_mode: AlphaMode2d::Mask(0.5),
                texture: Some(texture),
                ..default()
            });
            quads.insert(MeshMaterial2d(material.clone()));
            (quads.id(), Look::Still(material))
        });
        art.layers.insert(
            key,
            Baked {
                seen,
                hash,
                rot: view.rot,
                fade,
                year,
                next: None,
                bytes,
                pieces: layer.pieces.len(),
                quads,
            },
        );
    }
    art.stats.millis = spent.as_secs_f32() * 1000.0;
    art.stats.layers = art.layers.len();
    art.stats.pieces = art.layers.values().map(|b| b.pieces).sum();
    art.stats.bytes = art.layers.values().map(|b| b.bytes).sum();
    if art.stats.baked > 0 {
        debug!(
            "iso: baked {} layers in {:.1} ms; holding {} layers, {} pieces, {} KB",
            art.stats.baked,
            art.stats.millis,
            art.stats.layers,
            art.stats.pieces,
            art.stats.bytes / 1024
        );
    }
    art.drawn = Some(key);
}

/// One quad per piece of `layer`, in the order they are to be drawn where
/// two share a depth, each where a sprite of that piece would stand.
fn quad_mesh(layer: &iso::Layer, frame: Frame, levels: i32) -> Mesh {
    let count = layer.pieces.len();
    let (mut at, mut uv) = (Vec::with_capacity(count * 4), Vec::with_capacity(count * 4));
    let mut indices = Vec::with_capacity(count * 6);
    for piece in &layer.pieces {
        let (l, t, w, h) = layer.rect(piece);
        let (x, y) = layer.centre(frame, piece);
        let depth = frame.layer(layer.depth(frame, piece, levels), levels);
        let (x0, y1) = (x.round() - w as f32 / 2.0, y.round() + h as f32 / 2.0);
        let (x1, y0) = (x0 + w as f32, y1 - h as f32);
        let (u0, v0) = (l as f32 / layer.w as f32, t as f32 / layer.h as f32);
        let u1 = (l + w) as f32 / layer.w as f32;
        let v1 = (t + h) as f32 / layer.h as f32;
        let from = at.len() as u32;
        at.extend([
            [x0, y1, depth],
            [x0, y0, depth],
            [x1, y0, depth],
            [x1, y1, depth],
        ]);
        uv.extend([[u0, v0], [u0, v1], [u1, v1], [u1, v0]]);
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| from + i));
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(indices))
}

/// A tree part standing above the cut: its sprite centre and where its
/// column meets the view level, both on screen.
#[derive(Component)]
pub(crate) struct AboveCut {
    centre: Vec2,
    ground: Vec2,
}

/// The sprites above the cut and what they were last spawned for.
#[derive(Resource, Default)]
pub(crate) struct Canopy {
    atlas: Option<Handle<Image>>,
    drawn: Option<(u64, u64, u64, i32, u8)>,
    /// The time of the year the trees are painted at.
    year: Year,
    /// Trees being painted for the next, which takes longer than a frame.
    next: Option<std::thread::JoinHandle<(Year, Image)>>,
}

impl Canopy {
    fn turn(&mut self, year: Year, px: i32, images: &mut Assets<Image>) {
        let Some(atlas) = &self.atlas else {
            return;
        };
        if let Some(made) = self.next.take_if(|made| made.is_finished())
            && let Ok((at, image)) = made.join()
        {
            self.year = at;
            let _ = images.insert(atlas.id(), image);
        }
        if self.year != year && self.next.is_none() {
            let paint = move || (year, tree_image(year, px));
            self.next = Some(std::thread::spawn(paint));
        }
    }
}

fn tree_image(year: Year, px: i32) -> Image {
    let (width, height, rgba) = iso::tree_atlas(year, px);
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// Draws the crowns and trunks that stand above the cut, except round the
/// focus: the tile under the pointer, else the middle of the screen. They
/// are only spawned again when the map, the trees, the level or the turn
/// change; the pointer and camera only hide and show them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn canopy(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    map_art: Res<MapArt>,
    mut canopy: ResMut<Canopy>,
    mut images: ResMut<Assets<Image>>,
    camera: Query<&Transform, With<MainCamera>>,
    mut parts: Query<(Entity, &AboveCut, &mut Visibility)>,
) {
    if !view.iso {
        if canopy.drawn.take().is_some() {
            for (e, ..) in &parts {
                commands.entity(e).despawn();
            }
        }
        return;
    }
    let world = &sim.world;
    let map = world.map();
    let focus = view.seen.map_or_else(
        || {
            camera
                .single()
                .map_or(Vec2::ZERO, |t| t.translation.truncate())
        },
        |p| tile_world(&view, map, p),
    );
    let px = map_art.art.px();
    let year = map_art.art.drawn();
    canopy.turn(year, px, &mut images);
    let shown = |part: &AboveCut| {
        let (f, g, c) = (focus, part.ground, part.centre);
        if iso::hides_focus((f.x, f.y), (g.x, g.y), (c.x, c.y), px) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    };
    let key = (
        sim.era,
        map.version(),
        world.trees_version(),
        view.z,
        view.rot,
    );
    if canopy.drawn == Some(key) {
        for (_, part, mut visibility) in &mut parts {
            let now = shown(part);
            if *visibility != now {
                *visibility = now;
            }
        }
        return;
    }
    canopy.drawn = Some(key);
    for (e, ..) in &parts {
        commands.entity(e).despawn();
    }
    if canopy.atlas.is_none() {
        canopy.year = year;
        canopy.atlas = Some(images.add(tree_image(year, px)));
    }
    let atlas = canopy.atlas.clone().expect("just made");
    let size = map.size();
    let frame = Frame::new(view.rot, (size.0, size.1));
    let trees = world
        .tree_parts()
        .map(|(p, part, marked)| (p, render::TreeLook::of(world, p, part, marked)));
    for (p, look) in iso::above_cut(map, trees, view.z) {
        let (x, y, depth) = iso::tree_place(frame, p, px, size.2);
        let tile = (p.x as f32 + 0.5, p.y as f32 + 0.5);
        let (gx, gy) = frame.screen(tile, level_up(view.z));
        let part = AboveCut {
            centre: Vec2::new(x, y),
            ground: Vec2::new(gx, gy),
        };
        let (l, t, w, h) = iso::tree_rect(look, px);
        let visibility = shown(&part);
        commands.spawn((
            Sprite {
                image: atlas.clone(),
                rect: Some(Rect::new(
                    l as f32,
                    t as f32,
                    (l + w) as f32,
                    (t + h) as f32,
                )),
                ..default()
            },
            Transform::from_xyz(x.round(), y.round(), depth),
            visibility,
            part,
        ));
    }
}

/// A white diamond the size of a tile's floor, tinted for marks on tiles.
#[derive(Resource)]
pub(crate) struct Flat(pub(crate) Handle<Image>);

pub(crate) fn flat_image() -> Image {
    let (w, h) = (iso::W, iso::H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (
                (x as f32 + 0.5 - w as f32 / 2.0).abs(),
                (y as f32 + 0.5 - h as f32 / 2.0).abs(),
            );
            if dx / (w as f32 / 2.0) + dy / (h as f32 / 2.0) <= 1.0 {
                let o = ((y * w + x) * 4) as usize;
                rgba[o..o + 4].copy_from_slice(&[255; 4]);
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// Shapes a one-tile mark: a square in top-down, a floor diamond in iso.
pub(crate) fn mark(view: &View, flat: &Flat, sprite: &mut Sprite, scale: f32) {
    if view.iso {
        if sprite.image != flat.0 {
            sprite.image = flat.0.clone();
        }
        sprite.custom_size = Some(Vec2::new(iso::W as f32, iso::H as f32) * scale);
    } else {
        if sprite.image != Handle::<Image>::default() {
            sprite.image = Handle::default();
        }
        sprite.custom_size = Some(Vec2::splat(TILE as f32 * scale));
    }
}

/// The four corners (back, right, front, left on screen order of the
/// rectangle's own corners) of tiles `a` to `b` on the viewed level.
pub(crate) fn corners(view: &View, map: &Map, a: Pos, b: Pos) -> [Vec2; 4] {
    let up = level_up(view.z);
    let size = map.size();
    let (x0, y0) = (a.x.min(b.x) as f32, a.y.min(b.y) as f32);
    let (x1, y1) = (a.x.max(b.x) as f32 + 1.0, a.y.max(b.y) as f32 + 1.0);
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|c| world_of((true, view.rot), size, c, up))
}

/// What the pointer shows in the iso view: the nearest thing on the ray
/// down through the cut, walls by their tops, as a tile and the level it
/// is on. Tiles above the view level are cut away and never hit.
pub(crate) fn pick_through(view: &View, map: &Map, at: Vec2) -> Option<Pos> {
    let size = map.size();
    let frame = Frame::new(view.rot, (size.0, size.1));
    let lowest = (view.z - iso::DEPTH).max(0);
    for z in (lowest..=view.z).rev() {
        for top in [true, false] {
            let up = if top {
                ((z + 1) * iso::Z) as f32
            } else {
                iso::feet(Shape::Floor, z) as f32
            };
            let (gx, gy) = frame.ground((at.x, at.y), up);
            let (x, y) = (gx.floor() as i32, gy.floor() as i32);
            let p = Pos::new(x, y, z);
            let hit = map.get(p).is_some_and(|t| {
                if top {
                    t.shape() == Shape::Wall
                } else {
                    t.shape() != Shape::Open && t.shape() != Shape::Wall
                }
            });
            if hit {
                return Some(p);
            }
        }
    }
    None
}

/// The box to show as a parallelogram on the viewed level, and its colour.
#[derive(Resource, Default)]
pub(crate) struct IsoBox(pub(crate) Option<(Pos, Pos, Color)>);

/// A flat quadrilateral for drag boxes in iso, kept as one mesh entity.
#[derive(Component)]
pub(crate) struct IsoQuad;

pub(crate) fn iso_quad(
    mut commands: Commands,
    view: Res<View>,
    sim: Res<Sim>,
    boxed: Res<IsoBox>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
    mut quad: Query<(&mut Visibility, &MeshMaterial2d<ColorMaterial>, &Mesh2d), With<IsoQuad>>,
) {
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };
    let Ok((mut visibility, material, mesh)) = quad.single_mut() else {
        let mesh = meshes.add(Mesh::from(Rectangle::new(1.0, 1.0)));
        let material = materials.add(ColorMaterial::from_color(Color::NONE));
        commands.spawn((
            Mesh2d(mesh),
            MeshMaterial2d(material),
            Transform::from_xyz(0.0, 0.0, 6.0),
            Visibility::Hidden,
            IsoQuad,
        ));
        return;
    };
    let Some((a, b, color)) = boxed.0.filter(|_| view.iso) else {
        *visibility = Visibility::Hidden;
        return;
    };
    *visibility = Visibility::Inherited;
    let c = corners(&view, sim.world.map(), a, b);
    if let Some(mut m) = meshes.get_mut(&mesh.0) {
        m.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            c.map(|v| [v.x, v.y, 0.0]).to_vec(),
        );
        m.insert_indices(bevy::mesh::Indices::U32(vec![0, 2, 1, 0, 3, 2]));
    }
    if let Some(mut m) = materials.get_mut(&material.0) {
        m.color = color;
    }
}

#[cfg(test)]
#[path = "iso_view_tests.rs"]
mod tests;
