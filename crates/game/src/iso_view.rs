//! The isometric view in the game: chunks baked once per level and turn,
//! cut into one sprite per tile piece and sorted with the creatures by
//! depth. The top-down view is untouched and stays the default.

use super::*;
use render::iso::{self, Frame, Stamps};

/// The top-down chunk sprites, hidden while the iso view is on.
#[derive(Component)]
pub(crate) struct TopDown;

/// One baked piece (a block or a standing tree) of the iso view.
#[derive(Component)]
pub(crate) struct IsoPiece;

/// A chunk's level, baked.
struct Baked {
    hash: u64,
    rot: u8,
    fade: f32,
    bytes: usize,
    pieces: Vec<Entity>,
    /// Keeps the baked image alive while its sprites show it.
    _image: Option<Handle<Image>>,
}

/// What the last pass did, for the debug line and the tests.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Stats {
    /// Layers baked by the last pass, and how long that took.
    pub(crate) baked: usize,
    pub(crate) millis: f32,
    /// Layers held, their sprites, and their bytes of image.
    pub(crate) layers: usize,
    pub(crate) sprites: usize,
    pub(crate) bytes: usize,
}

type Drawn = ([u64; 11], i32, u8, Vec<(i32, i32, i32)>);

#[derive(Resource, Default)]
pub(crate) struct IsoArt {
    stamps: Option<Stamps>,
    layers: HashMap<(i32, i32, i32), Baked>,
    /// Map versions, the view level and turn, and the layers on show, as
    /// last drawn.
    drawn: Option<Drawn>,
    pub(crate) stats: Stats,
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

/// Keeps the middle of the screen on the same tile when the view turns or
/// switches between top-down and iso.
pub(crate) fn iso_camera(
    sim: Res<Sim>,
    view: Res<View>,
    mut was: Local<Option<(bool, u8)>>,
    mut camera: Query<&mut Transform, With<MainCamera>>,
) {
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
    map_art: Res<MapArt>,
    mut art: ResMut<IsoArt>,
    mut images: ResMut<Assets<Image>>,
    windows: Query<&Window>,
    camera: Query<(&Transform, &Projection), With<MainCamera>>,
    mut sprites: Query<&mut Sprite, With<IsoPiece>>,
    mut top: Query<&mut Visibility, With<TopDown>>,
) {
    let shown = if view.iso {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut v in &mut top {
        if *v != shown {
            *v = shown;
        }
    }
    let art = &mut *art;
    if !view.iso {
        if art.drawn.take().is_some() {
            for (_, baked) in art.layers.drain() {
                for e in baked.pieces {
                    commands.entity(e).despawn();
                }
            }
            art.stats = Stats::default();
        }
        return;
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
        Some([c.x - half.x, c.y - half.y, c.x + half.x, c.y + half.y])
    })();
    let mut wanted = Vec::new();
    for z in levels(view.z) {
        for cy in 0..size.1 / CHUNK {
            for cx in 0..size.0 / CHUNK {
                if on_screen(frame, (cx, cy), z, window) {
                    wanted.push((cx, cy, z));
                }
            }
        }
    }
    let versions = map_versions(&sim, &view);
    let key = (versions, view.z, view.rot, wanted);
    if art.drawn.as_ref() == Some(&key) {
        return;
    }
    let wanted = key.3.clone();
    let px = map_art.art.px();
    let IsoArt { stamps, layers, .. } = art;
    if !stamps.as_ref().is_some_and(|s| s.matches(view.rot, px)) {
        *stamps = Some(Stamps::new(view.rot, px));
    }
    let stamps = stamps.as_ref().expect("stamps were just made");
    let tops = iso::column_tops(map);
    let mut decor: HashMap<i32, Vec<render::Decor>> = HashMap::new();
    let (mut baked, mut spent) = (0, std::time::Duration::ZERO);
    for &(cx, cy, z) in &wanted {
        let fade = iso::fade(view.z, z);
        let marks = decor
            .entry(z)
            .or_insert_with(|| level_decor(world, z, view.feel.other_plans == 1));
        let hash = iso::layer_hash(map, &tops, marks, (cx, cy), (z, view.z));
        if let Some(b) = layers.get_mut(&(cx, cy, z))
            && b.hash == hash
            && b.rot == view.rot
        {
            if b.fade != fade {
                b.fade = fade;
                for &e in &b.pieces {
                    if let Ok(mut s) = sprites.get_mut(e) {
                        s.color = Color::srgb(fade, fade, fade);
                    }
                }
            }
            continue;
        }
        if let Some(old) = layers.remove(&(cx, cy, z)) {
            for e in old.pieces {
                commands.entity(e).despawn();
            }
        }
        let started = std::time::Instant::now();
        let layer = iso::bake_layer(
            &*map_art.art,
            map,
            marks,
            stamps,
            frame,
            (cx, cy),
            (z, view.z),
        );
        spent += started.elapsed();
        baked += 1;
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
        let mut pieces = Vec::with_capacity(layer.pieces.len());
        if let Some(handle) = &image {
            for piece in &layer.pieces {
                let (l, t, w, h) = layer.rect(piece);
                let (x, y) = layer.centre(frame, piece);
                let depth = frame.layer(layer.depth(frame, piece, size.2), size.2);
                pieces.push(
                    commands
                        .spawn((
                            Sprite {
                                image: handle.clone(),
                                rect: Some(Rect::new(
                                    l as f32,
                                    t as f32,
                                    (l + w) as f32,
                                    (t + h) as f32,
                                )),
                                color: Color::srgb(fade, fade, fade),
                                ..default()
                            },
                            Transform::from_xyz(x.round(), y.round(), depth),
                            IsoPiece,
                        ))
                        .id(),
                );
            }
        }
        layers.insert(
            (cx, cy, z),
            Baked {
                hash,
                rot: view.rot,
                fade,
                bytes,
                pieces,
                _image: image,
            },
        );
    }
    let gone: Vec<_> = layers
        .keys()
        .filter(|k| !wanted.contains(k))
        .copied()
        .collect();
    for k in gone {
        if let Some(old) = layers.remove(&k) {
            for e in old.pieces {
                commands.entity(e).despawn();
            }
        }
    }
    art.stats = Stats {
        baked,
        millis: spent.as_secs_f32() * 1000.0,
        layers: art.layers.len(),
        sprites: art.layers.values().map(|b| b.pieces.len()).sum(),
        bytes: art.layers.values().map(|b| b.bytes).sum(),
    };
    debug!(
        "iso: baked {} layers in {:.1} ms; holding {} layers, {} sprites, {} KB",
        art.stats.baked,
        art.stats.millis,
        art.stats.layers,
        art.stats.sprites,
        art.stats.bytes / 1024
    );
    art.drawn = Some(key);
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
    let atlas = canopy
        .atlas
        .get_or_insert_with(|| {
            let (width, height, rgba) = iso::tree_atlas(px);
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
            images.add(image)
        })
        .clone();
    let size = map.size();
    let frame = Frame::new(view.rot, (size.0, size.1));
    let trees = world.tree_parts().map(|(p, part, marked)| {
        let cave = world.cavern_of(p).is_some();
        (p, render::TreeLook { part, marked, cave })
    });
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
