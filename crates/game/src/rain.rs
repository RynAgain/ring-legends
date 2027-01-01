//! Rain, storms and snow falling over the view. Only drops are drawn here,
//! on top of the baked map, so neither the weather nor a falling drop
//! draws a tile again. Where each drop comes down follows from its tile
//! and the time alone: nothing repeats across the screen, tiles have no
//! seams, and a view held still shows the same drops.

use super::*;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::sprite_render::AlphaMode2d;
use render::iso::{self, Frame};
use sim::Weather;

/// How one kind of weather falls. Lengths are in tiles, times in seconds.
pub(crate) struct Style {
    /// Drops a tile has on the go.
    drops: u32,
    speed: f32,
    /// Sideways for each tile fallen.
    pub(crate) slant: f32,
    pub(crate) length: f32,
    pub(crate) width: f32,
    /// How long a landed drop shows, and the longest wait for the next.
    land: f32,
    rest: f32,
    colour: [u8; 3],
    alpha: f32,
    pub(crate) snow: bool,
}

const RAIN: Style = Style {
    drops: 4,
    speed: 14.0,
    slant: 0.16,
    length: 0.45,
    width: 0.045,
    land: 0.28,
    rest: 0.8,
    colour: [190, 214, 240],
    alpha: 0.6,
    snow: false,
};

const STORM: Style = Style {
    drops: 7,
    speed: 22.0,
    slant: 0.38,
    length: 0.7,
    width: 0.05,
    land: 0.24,
    rest: 0.4,
    colour: [176, 200, 232],
    alpha: 0.7,
    snow: false,
};

const SNOW: Style = Style {
    drops: 3,
    speed: 0.9,
    slant: 0.22,
    length: 0.1,
    width: 0.1,
    land: 1.0,
    rest: 1.0,
    colour: [245, 248, 255],
    alpha: 0.9,
    snow: true,
};

pub(crate) fn style(weather: Weather) -> Option<&'static Style> {
    match weather {
        Weather::Clear => None,
        Weather::Rain => Some(&RAIN),
        Weather::Storm => Some(&STORM),
        Weather::Snow => Some(&SNOW),
    }
}

impl Style {
    pub(crate) fn rgba(&self, alpha: f32) -> [f32; 4] {
        let [r, g, b] = self.colour;
        let c = Color::srgb_u8(r, g, b).to_linear();
        [c.red, c.green, c.blue, self.alpha * alpha]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Life {
    /// Tiles above where it will land.
    Falling(f32),
    /// How far through its splash, or its melting, 0 to 1.
    Landed(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drop {
    /// Where it lands, in tiles of the map.
    pub(crate) at: (f32, f32),
    pub(crate) life: Life,
    /// Sideways of the landing spot, while falling.
    pub(crate) aside: f32,
    /// 0 to 1: it comes into sight gently, not from nowhere.
    pub(crate) fade: f32,
}

fn mix(a: u32, b: u32) -> u32 {
    let mut h = (a ^ b.rotate_left(16)).wrapping_mul(0x9e37_79b1);
    h = (h ^ (h >> 15)).wrapping_add(b).wrapping_mul(0x85eb_ca77);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae3d);
    h ^ (h >> 16)
}

/// The `n`th of a few numbers in 0..1 that `seed` stands for.
fn roll(seed: u32, n: u32) -> f32 {
    (mix(seed, n.wrapping_add(77)) >> 8) as f32 / (1 << 24) as f32
}

/// What falls on `tile` at `secs`, from `height` tiles up. `keep` is the
/// share of the drops shown.
pub(crate) fn drops(
    style: &Style,
    (x, y): (i32, i32),
    height: f32,
    keep: f32,
    secs: f64,
    mut each: impl FnMut(Drop),
) {
    let here = mix(x as u32, y as u32);
    for i in 0..style.drops {
        let id = mix(here, i);
        if roll(id, 0) >= keep {
            continue;
        }
        let speed = style.speed * (0.85 + 0.3 * roll(id, 1));
        let falls = height / speed;
        let period = falls + style.land + style.rest * roll(id, 2);
        let turns = secs / f64::from(period) + f64::from(roll(id, 3));
        let into = turns.fract() as f32 * period;
        let fall = mix(id, turns.floor() as i64 as u32);
        let at = (x as f32 + roll(fall, 0), y as f32 + roll(fall, 1));
        if into < falls {
            let up = height - into * speed;
            let sway = if style.snow {
                let phase = std::f32::consts::TAU * (into / 2.6 + roll(fall, 2));
                0.3 * phase.sin() * up.min(1.0)
            } else {
                0.0
            };
            each(Drop {
                at,
                life: Life::Falling(up),
                aside: style.slant * up + sway,
                fade: (into / falls * 5.0).min(1.0),
            });
        } else if into < falls + style.land {
            each(Drop {
                at,
                life: Life::Landed((into - falls) / style.land),
                aside: 0.0,
                fade: 1.0,
            });
        }
    }
}

#[derive(Default, Debug, PartialEq)]
pub(crate) struct Quads {
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Quads {
    pub(crate) fn add(&mut self, corners: [Vec3; 4], colour: [f32; 4]) {
        let n = self.positions.len() as u32;
        self.positions.extend(corners.map(|c| c.to_array()));
        self.colours.extend([colour; 4]);
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| n + i));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub(crate) fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The specks a drop throws up on the ground, as offsets sideways and up
/// with a size, `f` of the way through.
pub(crate) fn specks(f: f32) -> [(f32, f32, f32); 3] {
    let up = 4.0 * f * (1.0 - f);
    [(-0.16, 0.14), (0.03, 0.22), (0.15, 0.11)].map(|(x, y)| (x * (0.3 + f), y * up, 0.065))
}

/// The corners of a ring on water, as pairs inside and outside it.
pub(crate) fn ring(f: f32) -> impl Iterator<Item = [(f32, f32); 2]> {
    const SIDES: u32 = 10;
    let (inner, outer) = (0.04 + 0.2 * f, 0.085 + 0.2 * f);
    (0..=SIDES).map(move |i| {
        let (sin, cos) = (std::f32::consts::TAU * i as f32 / SIDES as f32).sin_cos();
        [(cos * inner, sin * inner), (cos * outer, sin * outer)]
    })
}

/// What a falling drop first meets in a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Top {
    pub(crate) z: i32,
    pub(crate) shape: Shape,
    /// The player has seen it.
    pub(crate) seen: bool,
}

/// The top of each column, found when first asked for and kept until the
/// map changes.
#[derive(Default)]
pub(crate) struct Tops {
    of: (u64, u64),
    wide: i32,
    cells: Vec<Option<Top>>,
}

impl Tops {
    pub(crate) fn follow(&mut self, era: u64, map: &Map) {
        let (sx, sy, _) = map.size();
        let of = (era, map.version());
        if self.of != of || self.cells.len() != (sx * sy) as usize {
            self.of = of;
            self.wide = sx;
            self.cells.clear();
            self.cells.resize((sx * sy) as usize, None);
        }
    }

    /// `None` off the map.
    pub(crate) fn at(&mut self, map: &Map, (x, y): (i32, i32)) -> Option<Top> {
        if !(0..self.wide).contains(&x) || y < 0 {
            return None;
        }
        let cell = self.cells.get_mut((y * self.wide + x) as usize)?;
        Some(*cell.get_or_insert_with(|| {
            (0..map.size().2)
                .rev()
                .filter_map(|z| Some((z, map.get(Pos::new(x, y, z))?)))
                .find(|(_, t)| !t.revealed() || t.shape() != Shape::Open)
                .map_or(
                    Top {
                        z: 0,
                        shape: Shape::Open,
                        seen: false,
                    },
                    |(z, t)| Top {
                        z,
                        shape: t.shape(),
                        seen: t.revealed(),
                    },
                )
        }))
    }
}

/// Whether a drop landing at `p` falls in water.
pub(crate) fn wet(world: &World, p: Pos, shape: Shape) -> bool {
    shape == Shape::Liquid || world.flowing_water().contains_key(&p)
}

/// The part of the world on screen: left, bottom, right and top.
type Window2 = [f32; 4];

/// From how high drops are seen falling, in tiles: from above, and from a
/// corner, where the air over the ground is in sight too.
const ABOVE: f32 = 3.0;
const CORNER: f32 = 6.0;
/// In front of the creatures (9.1 to 9.9), behind names (10).
const FLAT_Z: f32 = 9.95;
/// In front of the blocks and creatures (0 to 4), behind the markers (4.5).
const ISO_Z: f32 = 4.4;

/// Everything falling in `window`, as seen at `zoom` world units a pixel.
/// Zoomed out, fewer and larger drops keep the screen as full.
pub(crate) fn falling(
    world: &World,
    view: &View,
    tops: &mut Tops,
    window: Window2,
    zoom: f32,
    secs: f64,
) -> Quads {
    let mut out = Quads::default();
    let Some(style) = style(world.weather()) else {
        return out;
    };
    let map = world.map();
    let size = map.size();
    let tile = TILE as f32;
    let grow = zoom.max(1.0);
    let keep = 1.0 / (grow * grow);
    let frame = Frame::new(view.rot, (size.0, size.1));
    let height = if view.iso { CORNER } else { ABOVE };
    let [l, b, r, t] = window;
    // Drops landing under the window are seen falling in it.
    let (l, b) = (l - style.slant * height * tile, b - height * tile);
    let ups = if view.iso {
        [
            ((view.z - iso::DEPTH).max(0) * iso::Z) as f32,
            ((view.z + 1) * iso::Z) as f32,
        ]
    } else {
        [0.0; 2]
    };
    let looking = (view.iso, view.rot);
    let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
    for up in ups {
        for corner in [(l, b), (r, b), (l, t), (r, t)] {
            let at = Vec2::from(iso_view::tile_of(looking, size, corner.into(), up));
            (low, high) = (low.min(at), high.max(at));
        }
    }
    let (low, high) = (low.floor().as_ivec2(), high.floor().as_ivec2());
    for y in low.y.max(0)..=high.y.min(size.1 - 1) {
        for x in low.x.max(0)..=high.x.min(size.0 - 1) {
            let Some(top) = tops.at(map, (x, y)).filter(|top| top.seen) else {
                continue;
            };
            let under = view.z - top.z;
            if under < 0 || (view.iso && under > iso::DEPTH) {
                continue;
            }
            let p = Pos::new(x, y, top.z);
            let surface = match top.shape {
                _ if !view.iso => 0.0,
                Shape::Wall => ((top.z + 1) * iso::Z) as f32,
                shape => iso::feet(shape, top.z) as f32,
            };
            let middle =
                iso_view::world_of(looking, size, (x as f32 + 0.5, y as f32 + 0.5), surface);
            let near = |v: f32, from: f32, to: f32| v > from - 2.0 * tile && v < to + 2.0 * tile;
            if !near(middle.x, l, r) || !near(middle.y, b, t) {
                continue;
            }
            let lands = view.iso || under == 0 || (view.deep && under <= render::DEEP_LEVELS);
            let water = lands && wet(world, p, top.shape);
            // Under a roof or in the rock, as the viewed level cuts it.
            let mut open = |at: Vec2| {
                let up = if view.iso { ups[1] } else { 0.0 };
                let (x, y) = iso_view::tile_of(looking, size, at, up);
                tops.at(map, (x.floor() as i32, y.floor() as i32))
                    .map_or(view.iso, |top| top.seen && top.z <= view.z)
            };
            drops(style, (x, y), height, keep, secs, |drop| {
                let ground = iso_view::world_of(looking, size, drop.at, surface);
                let depth = |up: f32| {
                    if view.iso {
                        let up = surface / iso::Z as f32 + up;
                        frame.layer(frame.drop_depth(drop.at, top.z, up), size.2) - ISO_Z
                    } else {
                        0.0
                    }
                };
                match drop.life {
                    Life::Falling(up) => {
                        let foot = ground + Vec2::new(drop.aside, up) * tile;
                        let along = if style.snow {
                            Vec2::Y * style.length
                        } else {
                            Vec2::new(style.slant, 1.0).normalize() * style.length
                        } * tile
                            * grow;
                        if open(foot) && open(foot + along / 2.0) && open(foot + along) {
                            let across = Vec2::new(along.y, -along.x).normalize()
                                * (style.width * tile * grow / 2.0);
                            let z = depth(up);
                            let corners = [
                                foot - across,
                                foot + across,
                                foot + along + across,
                                foot + along - across,
                            ];
                            out.add(corners.map(|c| c.extend(z)), style.rgba(drop.fade));
                        }
                    }
                    Life::Landed(f) if lands => {
                        let z = depth(0.0);
                        let colour = style.rgba(1.0 - f);
                        let scale = tile * grow;
                        let mut square = |at: Vec2, side: f32| {
                            if !view.iso && !open(at) {
                                return;
                            }
                            let (a, b) = (at - side / 2.0, at + side / 2.0);
                            let corners = [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)];
                            out.add(corners.map(|c| c.extend(z)), colour);
                        };
                        if style.snow {
                            square(
                                ground + Vec2::Y * style.length * scale / 2.0,
                                style.width * scale,
                            );
                        } else if water {
                            let flat = if view.iso { 0.5 } else { 1.0 };
                            let place = |(x, y): (f32, f32)| {
                                (ground + Vec2::new(x, y * flat) * scale).extend(z)
                            };
                            let mut last: Option<[Vec3; 2]> = None;
                            for pair in ring(f) {
                                let [inner, outer] = pair.map(place);
                                if let Some([a, b]) = last.replace([inner, outer])
                                    && (view.iso || open((a + outer).truncate() / 2.0))
                                {
                                    out.add([a, b, outer, inner], colour);
                                }
                            }
                        } else {
                            for (x, y, side) in specks(f) {
                                square(ground + Vec2::new(x, y) * scale, side * scale);
                            }
                        }
                    }
                    Life::Landed(_) => {}
                }
            });
        }
    }
    out
}

type Shown = ((u64, u64), Weather, (i32, bool, bool, u8), [f32; 5], f64);

#[derive(Resource, Default)]
pub(crate) struct Rain {
    /// Seconds of play gone by: the same pace at every speed.
    pub(crate) secs: f64,
    /// Sim time at the last frame, in ticks.
    last: Option<f64>,
    pub(crate) tops: Tops,
    drawn: Option<(Entity, Handle<Mesh>)>,
    shown: Option<Shown>,
}

impl Rain {
    fn pass(&mut self, sim: &Sim) {
        let now = sim.world.tick() as f64 + f64::from(sim.accumulator);
        let last = self.last.replace(now).unwrap_or(now);
        if !sim.paused {
            self.secs += ((now - last) / f64::from(SPEEDS[sim.speed])).clamp(0.0, 0.25);
        }
    }

    fn clear(&mut self, commands: &mut Commands) {
        if let Some((entity, _)) = self.drawn.take() {
            commands.entity(entity).despawn();
        }
        self.shown = None;
    }
}

pub(crate) fn pass(sim: Res<Sim>, mut rain: ResMut<Rain>) {
    rain.pass(&sim);
}

pub(crate) fn leave(mut commands: Commands, mut rain: ResMut<Rain>) {
    rain.clear(&mut commands);
    *rain = Rain::default();
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut rain: ResMut<Rain>,
    windows: Query<&Window>,
    camera: Query<(&Transform, &Projection), With<MainCamera>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
) {
    let rain = &mut *rain;
    let weather = sim.world.weather();
    if !weather.falls() || view.first_person.is_some() {
        rain.clear(&mut commands);
        return;
    }
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };
    let (Ok((at, Projection::Orthographic(o))), Ok(window)) = (camera.single(), windows.single())
    else {
        return;
    };
    let half = window.size() / 2.0 * o.scale;
    let c = at.translation.truncate();
    let around = [c.x - half.x, c.y - half.y, c.x + half.x, c.y + half.y];
    let map = sim.world.map();
    let [l, b, r, t] = around;
    let key = (
        (sim.era, map.version()),
        weather,
        (view.z, view.deep, view.iso, view.rot),
        [l, b, r, t, o.scale],
        rain.secs,
    );
    if rain.shown == Some(key) {
        return;
    }
    rain.shown = Some(key);
    rain.tops.follow(sim.era, map);
    let quads = falling(
        &sim.world,
        &view,
        &mut rain.tops,
        around,
        o.scale,
        rain.secs,
    );
    if quads.is_empty() {
        if let Some((entity, _)) = rain.drawn.take() {
            commands.entity(entity).despawn();
        }
        return;
    }
    let z = if view.iso { ISO_Z } else { FLAT_Z };
    let place = Transform::from_xyz(0.0, 0.0, z);
    if let Some((entity, mesh)) = &rain.drawn {
        let _ = meshes.insert(mesh, quads.mesh());
        commands.entity(*entity).insert(place);
        return;
    }
    let mesh = meshes.add(quads.mesh());
    let material = materials.add(ColorMaterial {
        alpha_mode: AlphaMode2d::Blend,
        ..default()
    });
    let entity = commands
        .spawn((
            Mesh2d(mesh.clone()),
            MeshMaterial2d(material),
            place,
            NoFrustumCulling,
        ))
        .id();
    rain.drawn = Some((entity, mesh));
}

#[cfg(test)]
#[path = "rain_tests.rs"]
pub(crate) mod tests;
