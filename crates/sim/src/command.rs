use crate::{CitizenId, JobId, MaterialId, Pos};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DigKind {
    /// Wall becomes floor.
    Floor,
    /// Wall or floor becomes an up/down stair.
    Stair,
    /// Wall or floor is removed, leaving open space. A wall directly below
    /// becomes a ramp, so the hole can be walked down into.
    Channel,
    /// Wall becomes a ramp up to the next level.
    Ramp,
}

impl DigKind {
    pub const ALL: [DigKind; 4] = [
        DigKind::Floor,
        DigKind::Stair,
        DigKind::Channel,
        DigKind::Ramp,
    ];

    pub fn can_dig(self, shape: crate::Shape) -> bool {
        use crate::Shape::{Floor, Wall};
        match self {
            DigKind::Floor | DigKind::Ramp => shape == Wall,
            DigKind::Stair | DigKind::Channel => matches!(shape, Wall | Floor),
        }
    }
}

/// Inclusive box of tiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    min: Pos,
    max: Pos,
}

impl Area {
    pub fn new(a: Pos, b: Pos) -> Area {
        Area {
            min: Pos::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            max: Pos::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        }
    }

    pub fn single(p: Pos) -> Area {
        Area { min: p, max: p }
    }

    pub fn min(self) -> Pos {
        self.min
    }

    pub fn max(self) -> Pos {
        self.max
    }

    /// The part of this area inside a map of `size` tiles, if any.
    pub fn clamped(self, size: (i32, i32, i32)) -> Option<Area> {
        let min = Pos::new(self.min.x.max(0), self.min.y.max(0), self.min.z.max(0));
        let max = Pos::new(
            self.max.x.min(size.0 - 1),
            self.max.y.min(size.1 - 1),
            self.max.z.min(size.2 - 1),
        );
        (min.x <= max.x && min.y <= max.y && min.z <= max.z).then_some(Area { min, max })
    }

    /// Positions in z, then y, then x order.
    pub fn positions(self) -> impl Iterator<Item = Pos> {
        let Area { min, max } = self;
        (min.z..=max.z).flat_map(move |z| {
            (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| Pos::new(x, y, z)))
        })
    }
}

/// Everything a player (or a script, or a test) can do to the world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    SpawnCitizen { at: Pos },
    Designate { area: Area, kind: DigKind },
    CancelDesignation { area: Area },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    CitizenSpawned {
        citizen: CitizenId,
        at: Pos,
    },
    SpawnRejected {
        at: Pos,
    },
    JobAssigned {
        job: JobId,
        citizen: CitizenId,
    },
    JobAbandoned {
        job: JobId,
        citizen: CitizenId,
    },
    JobCancelled {
        job: JobId,
    },
    TileDug {
        at: Pos,
        material: MaterialId,
        kind: DigKind,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_normalises_and_clamps() {
        let area = Area::new(Pos::new(5, -2, 3), Pos::new(-1, 4, 3));
        assert_eq!(area.min(), Pos::new(-1, -2, 3));
        let clamped = area.clamped((4, 4, 4)).unwrap();
        assert_eq!(clamped.min(), Pos::new(0, 0, 3));
        assert_eq!(clamped.max(), Pos::new(3, 3, 3));
        assert_eq!(clamped.positions().count(), 16);
        assert_eq!(Area::single(Pos::new(9, 9, 9)).clamped((4, 4, 4)), None);
    }
}
