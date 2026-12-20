//! Map overlays: one tint over the viewed level, one at a time, from
//! temperature, room value, beauty, danger, footsteps, ley, power or fluids.

use sim::{Pos, World};

type Rgba = [u8; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Overlay {
    #[default]
    Off,
    Temperature,
    Rooms,
    Beauty,
    Danger,
    Paths,
    Ley,
    Power,
    Fluids,
}

impl Overlay {
    pub fn next(self) -> Overlay {
        match self {
            Overlay::Off => Overlay::Temperature,
            Overlay::Temperature => Overlay::Rooms,
            Overlay::Rooms => Overlay::Beauty,
            Overlay::Beauty => Overlay::Danger,
            Overlay::Danger => Overlay::Paths,
            Overlay::Paths => Overlay::Ley,
            Overlay::Ley => Overlay::Power,
            Overlay::Power => Overlay::Fluids,
            Overlay::Fluids => Overlay::Off,
        }
    }

    /// Every overlay in the order the key cycles them, off first.
    pub const ALL: [Overlay; 9] = [
        Overlay::Off,
        Overlay::Temperature,
        Overlay::Rooms,
        Overlay::Beauty,
        Overlay::Danger,
        Overlay::Paths,
        Overlay::Ley,
        Overlay::Power,
        Overlay::Fluids,
    ];

    /// What the button for it says.
    pub fn label(self) -> &'static str {
        match self {
            Overlay::Off => "Normal",
            Overlay::Temperature => "Heat",
            other => other.name(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Overlay::Off => "off",
            Overlay::Temperature => "Temperature",
            Overlay::Rooms => "Rooms",
            Overlay::Beauty => "Beauty",
            Overlay::Danger => "Danger",
            Overlay::Paths => "Paths",
            Overlay::Ley => "Ley",
            Overlay::Power => "Power",
            Overlay::Fluids => "Fluids",
        }
    }
}

/// RGBA pixels for level `z`, one per tile row by row, transparent where
/// the overlay has nothing to say or the ground is unseen.
pub fn paint(world: &World, overlay: Overlay, z: i32) -> Vec<u8> {
    let (w, h, _) = world.map().size();
    let grid = match overlay {
        Overlay::Rooms => world.room_value_grid(z),
        Overlay::Beauty => world.beauty_grid(z),
        Overlay::Danger => world.danger_grid(z),
        Overlay::Paths => world.traffic_grid(z),
        _ => Vec::new(),
    };
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let p = Pos::new(x, y, z);
            let seen = world.map().get(p).is_some_and(|t| t.revealed());
            let value = grid.get((y * w + x) as usize).copied().unwrap_or(0);
            let tint = if seen {
                tint(world, overlay, p, value)
            } else {
                [0; 4]
            };
            out.extend_from_slice(&tint);
        }
    }
    out
}

fn tint(world: &World, overlay: Overlay, p: Pos, value: u8) -> Rgba {
    let v = u32::from(value);
    match overlay {
        Overlay::Off => [0; 4],
        Overlay::Temperature => heat_tint(world.temperature_at(p)),
        Overlay::Rooms | Overlay::Beauty | Overlay::Danger | Overlay::Paths => graded(overlay, v),
        Overlay::Ley => ley_tint(world),
        Overlay::Power => power_tint(world, p),
        Overlay::Fluids => fluid_tint(world, p),
    }
}

/// The overlays that grade a number per tile: colour and strength.
fn graded(overlay: Overlay, v: u32) -> Rgba {
    match overlay {
        Overlay::Rooms => scaled([240, 200, 90], v, 3, 40),
        Overlay::Beauty => scaled([130, 220, 150], v, 1, 20),
        Overlay::Danger => scaled([230, 60, 50], v, 1, 0),
        _ => scaled([240, 150, 60], v, 1, 20),
    }
}

/// What the legend strip says: the two ends of the scale and colours
/// from the low end to the high end.
pub struct Legend {
    pub low: &'static str,
    pub high: &'static str,
    pub ramp: Vec<Rgba>,
}

/// The legend of an overlay, none when it is off.
pub fn legend(overlay: Overlay) -> Option<Legend> {
    let (low, high, ramp) = match overlay {
        Overlay::Off => return None,
        Overlay::Temperature => ("cold", "hot", [-10, 5, 15, 27, 40].map(heat_tint).to_vec()),
        Overlay::Rooms | Overlay::Beauty | Overlay::Danger | Overlay::Paths => {
            let (low, high) = match overlay {
                Overlay::Rooms => ("plain", "rich"),
                Overlay::Beauty => ("ugly", "lovely"),
                Overlay::Danger => ("safe", "deadly"),
                _ => ("quiet", "busy"),
            };
            (
                low,
                high,
                [1, 20, 50, 100, 200].map(|v| graded(overlay, v)).to_vec(),
            )
        }
        Overlay::Ley => (
            "weak",
            "charged",
            vec![[150, 90, 230, 40], [150, 90, 230, 150]],
        ),
        Overlay::Power => (
            "none",
            "full",
            vec![[215, 50, 50, 150], [230, 180, 50, 150], [75, 205, 90, 150]],
        ),
        Overlay::Fluids => (
            "water",
            "magma",
            vec![[60, 130, 240, 120], [240, 110, 30, 150]],
        ),
    };
    Some(Legend { low, high, ramp })
}

/// `color` at `value` times `num` over 2 plus `base` of 255, or clear
/// when there is no value.
fn scaled(color: [u8; 3], value: u32, num: u32, base: u32) -> Rgba {
    if value == 0 {
        return [0; 4];
    }
    let alpha = (base + value * num).min(200) as u8;
    [color[0], color[1], color[2], alpha]
}

/// Blue below freezing through green to red in the heat.
fn heat_tint(degrees: i32) -> Rgba {
    let t = (degrees.clamp(-10, 40) + 10) as u32;
    let (r, g, b) = if t < 25 {
        (0, t * 8, 200 - t * 8)
    } else {
        ((t - 25) * 10, 200 - (t - 25) * 8, 0)
    };
    [r as u8, g as u8, b as u8, 110]
}

fn ley_tint(world: &World) -> Rgba {
    let charge = world.charge();
    let alpha = 30 + charge.now.min(charge.size).min(120);
    [150, 90, 230, alpha as u8]
}

fn power_tint(world: &World, p: Pos) -> Rgba {
    if world
        .furniture()
        .get(&p)
        .is_none_or(|f| f.power_role().is_none())
    {
        return [0; 4];
    }
    match world.power_ratio(p) {
        100 => [75, 205, 90, 150],
        0 => [215, 50, 50, 150],
        _ => [230, 180, 50, 150],
    }
}

fn fluid_tint(world: &World, p: Pos) -> Rgba {
    let magma = u32::from(world.magma_depth(p));
    let water = u32::from(world.water_depth(p));
    if magma > 0 {
        [240, 110, 30, (80 + magma * 15) as u8]
    } else if water > 0 {
        [60, 130, 240, (60 + water * 15) as u8]
    } else {
        [0; 4]
    }
}
