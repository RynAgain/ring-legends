//! Lines on the map from the open workshop to the stockpiles it takes
//! from and gives to, so a link can be seen where it lies.

use crate::*;

const FROM: Color = Color::srgba(0.35, 0.65, 1.0, 0.85);
const TO: Color = Color::srgba(1.0, 0.65, 0.25, 0.85);
const THICK: f32 = 2.0;
const DEPTH: f32 = 4.6;

#[derive(Component)]
pub(crate) struct LinkLine;

/// The middle, angle and length of the line from one point to another.
pub(crate) fn segment(a: (f32, f32), b: (f32, f32)) -> ((f32, f32), f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    (
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
        dy.atan2(dx),
        dx.hypot(dy),
    )
}

/// Each link of the open workshop: the stockpile tile and its colour, on
/// the level being viewed.
pub(crate) fn ends(world: &World, view: &View) -> Vec<(Pos, Pos, Color)> {
    let Some(hud::SitePage::Workshop(at)) = view.site_page else {
        return Vec::new();
    };
    let Some(shop) = world.workshops().get(&at) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (link, color) in [(Link::TakeFrom, FROM), (Link::GiveTo, TO)] {
        for &p in shop.links(link) {
            if p.z == view.z && at.z == view.z {
                out.push((at, p, color));
            }
        }
    }
    out
}

pub(crate) fn draw(
    mut commands: Commands,
    sim: Res<Sim>,
    view: Res<View>,
    mut lines: Query<(&mut Transform, &mut Sprite, &mut Visibility), With<LinkLine>>,
) {
    let map = sim.world.map();
    let mut slots = lines.iter_mut();
    for (from, to, color) in ends(&sim.world, &view) {
        let (a, b) = (tile_world(&view, map, from), tile_world(&view, map, to));
        let (a, b) = ((a.x, a.y), (b.x, b.y));
        let ((x, y), angle, len) = segment(a, b);
        let transform =
            Transform::from_xyz(x, y, DEPTH).with_rotation(Quat::from_rotation_z(angle));
        if let Some((mut t, mut sprite, mut visibility)) = slots.next() {
            *t = transform;
            sprite.color = color;
            sprite.custom_size = Some(Vec2::new(len, THICK));
            *visibility = Visibility::Inherited;
        } else {
            commands.spawn((
                Sprite::from_color(color, Vec2::new(len, THICK)),
                transform,
                LinkLine,
            ));
        }
    }
    for (_, _, mut visibility) in slots {
        *visibility = Visibility::Hidden;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segment_runs_from_one_end_to_the_other() {
        let (mid, angle, len) = segment((0.0, 0.0), (30.0, 40.0));
        assert_eq!(mid, (15.0, 20.0));
        assert!((len - 50.0).abs() < 0.001);
        assert!((angle - (40.0f32).atan2(30.0)).abs() < 0.001);
    }

    #[test]
    fn a_segment_to_itself_has_no_length() {
        assert_eq!(segment((5.0, 5.0), (5.0, 5.0)).2, 0.0);
    }
}
