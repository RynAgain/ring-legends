//! Constructions. Planned furniture or a planned wall is a site. A builder
//! fetches what the piece costs a load at a time, reserving each load at
//! its pile like a haul, then puts the piece together standing on the
//! site. A finished wall turns the floor tile into a wall of blocks.

use std::collections::BTreeMap;

use super::climb::lift_of;
use super::haul::Waiting;
use super::treewait::footprint;
use super::{
    CARRY, CitizenId, Furniture, ItemId, ItemKind, MAX_LIFT, MechKind, WorkshopKind, World,
};
use crate::path::for_each_step;
use crate::{Area, Event, Labors, MaterialId, Pos, Shape, Tile, material};

/// What pieces are built from.
pub const BUILD_MATERIALS: [MaterialId; 5] = [
    material::STONE,
    material::ORE,
    material::BLOCK,
    material::METAL,
    material::WOOD,
];
/// Ticks of work to put a supplied piece together.
pub const BUILD_TICKS: u32 = 40;
/// A pocket this small or smaller, cut off from more, is a trap; a bigger one is a room.
const POCKET_TILES: usize = 4;
/// Builders one assignment pass sends out.
pub const BUILD_TRIPS_PER_PASS: usize = 8;

/// Something builders put up.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Piece {
    Furniture(Furniture),
    Wall,
    Mechanism(MechKind),
    /// A floor over open air, or a roof over a room: one piece, whichever
    /// is under it.
    Floor,
    /// A stair that links the levels, on a floor or one level up a stair.
    Stair,
    /// A ramp on a floor, up to the next level.
    Ramp,
}

/// Part of a piece's cost: `amount` units of `materials` in any mix.
/// The parts of one piece share no material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub materials: &'static [MaterialId],
    pub amount: u16,
}

/// The materials builders are held to, one for a part of a piece's cost; a
/// part with none takes any. One or none is saved as the `Option` it was.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Picks {
    #[default]
    Any,
    One(MaterialId),
    Two(MaterialId, MaterialId),
}

impl Picks {
    pub fn new(first: Option<MaterialId>, second: Option<MaterialId>) -> Picks {
        match (first, second) {
            (Some(a), Some(b)) => Picks::Two(a, b),
            (Some(m), None) | (None, Some(m)) => Picks::One(m),
            (None, None) => Picks::Any,
        }
    }

    pub fn iter(self) -> impl Iterator<Item = MaterialId> {
        let (a, b) = match self {
            Picks::Any => (None, None),
            Picks::One(a) => (Some(a), None),
            Picks::Two(a, b) => (Some(a), Some(b)),
        };
        a.into_iter().chain(b)
    }

    /// The pick `part` is held to.
    pub fn for_part(self, part: &Part) -> Option<MaterialId> {
        self.iter()
            .find(|&m| part.materials.contains(&material::class(m)))
    }

    /// Those `piece` can use, in the order of its cost.
    pub fn for_piece(self, piece: Piece) -> Picks {
        let mut parts = piece.cost().iter().filter_map(|p| self.for_part(p));
        Picks::new(parts.next(), parts.next())
    }
}

impl From<Option<MaterialId>> for Picks {
    fn from(m: Option<MaterialId>) -> Picks {
        Picks::new(m, None)
    }
}

const ROUGH: &[MaterialId] = &[material::STONE, material::ORE, material::BLOCK];
/// What a door or hatch can be made of: planks, blocks or metal. Left on
/// Any, a door takes no metal, so it stays for the walls; metal is for a
/// door the player picks it for.
const DOOR_STUFF: &[MaterialId] = &[material::WOOD, material::BLOCK, material::METAL];
const BED_STUFF: &[MaterialId] = &[
    material::STONE,
    material::ORE,
    material::BLOCK,
    material::WOOD,
];

/// Whether a tile of `m` is what builders make things of, so it is not
/// bare rock or soil.
fn built_stuff(m: MaterialId) -> bool {
    m == material::BLOCK
        || material::class(m) == material::WOOD
        || material::block_stone(m).is_some()
        || material::is_bar(m)
}

impl Piece {
    pub fn cost(self) -> &'static [Part] {
        match self {
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Smelter)) => &[Part {
                materials: ROUGH,
                amount: 3,
            }],
            // The saw is metal, so stonecutting waits for the first smelt.
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Stonecutter)) => &[
                Part {
                    materials: &[material::STONE, material::ORE],
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            // A carpenter's bench is wood with a metal saw, a forge a
            // stone hearth with a metal anvil.
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter)) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Forge)) => &[
                Part {
                    materials: ROUGH,
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 2,
                },
            ],
            // Nothing that burns stands over magma.
            Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaForge)) => &[
                Part {
                    materials: ROUGH,
                    amount: 3,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 3,
                },
            ],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::MagmaSmelter)) => &[
                Part {
                    materials: ROUGH,
                    amount: 4,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            // A butcher's block needs a metal knife, a smokehouse a stone
            // hearth under a wooden rack.
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Butcher)) => &[
                Part {
                    materials: ROUGH,
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Smokehouse)) => &[
                Part {
                    materials: ROUGH,
                    amount: 2,
                },
                Part {
                    materials: &[material::WOOD],
                    amount: 2,
                },
            ],
            // A kitchen is a stone hearth with a metal pot, a brewery
            // wooden vats.
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Kitchen)) => &[
                Part {
                    materials: ROUGH,
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Loom)) => &[Part {
                materials: &[material::WOOD],
                amount: 4,
            }],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Tannery)) => &[
                Part {
                    materials: ROUGH,
                    amount: 2,
                },
                Part {
                    materials: &[material::WOOD],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Scriptorium)) => &[Part {
                materials: &[material::WOOD],
                amount: 4,
            }],
            // A bench with a grinding wheel of stone.
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Jeweler)) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 3,
                },
                Part {
                    materials: ROUGH,
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Bookcase) => &[Part {
                materials: &[material::WOOD],
                amount: 3,
            }],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Brewery)) => &[Part {
                materials: &[material::WOOD],
                amount: 3,
            }],
            Piece::Wall => &[Part {
                materials: &BUILD_MATERIALS,
                amount: 1,
            }],
            Piece::Stair | Piece::Ramp => &[Part {
                materials: &BUILD_MATERIALS,
                amount: 2,
            }],
            // A box of planks or blocks, nothing fine about it.
            Piece::Furniture(Furniture::CompostBin) => &[Part {
                materials: BED_STUFF,
                amount: 2,
            }],
            Piece::Furniture(Furniture::Depot) => &[Part {
                materials: BED_STUFF,
                amount: 4,
            }],
            Piece::Furniture(
                Furniture::WeaponRack | Furniture::ArmorStand | Furniture::ArcheryTarget,
            ) => &[Part {
                materials: BED_STUFF,
                amount: 2,
            }],
            // Beams of wood with a metal fitting a unit of metal each.
            Piece::Furniture(Furniture::Ballista) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 6,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 2,
                },
            ],
            Piece::Furniture(Furniture::Catapult) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 8,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Axle) => &[Part {
                materials: &[material::WOOD],
                amount: 1,
            }],
            Piece::Furniture(Furniture::Gear) => &[Part {
                materials: &[material::WOOD],
                amount: 2,
            }],
            Piece::Furniture(
                Furniture::WaterWheel | Furniture::Windmill | Furniture::Treadmill,
            ) => &[Part {
                materials: &[material::WOOD],
                amount: 6,
            }],
            // Machines are wood with metal fittings; the trip-hammer
            // and the saw take more metal than a millstone.
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Millstone)) => &[
                Part {
                    materials: ROUGH,
                    amount: 4,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Quern)) => &[Part {
                materials: ROUGH,
                amount: 2,
            }],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Saw)) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 3,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 2,
                },
            ],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::TripHammer)) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 3,
                },
            ],
            Piece::Furniture(Furniture::Belt(_) | Furniture::Chute) => &[Part {
                materials: &[material::WOOD],
                amount: 1,
            }],
            Piece::Furniture(Furniture::Track | Furniture::TrackStop) => &[Part {
                materials: &[material::WOOD],
                amount: 1,
            }],
            Piece::Furniture(Furniture::MotorTrack | Furniture::Lift) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Bellows) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Motor) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::OfferingPlace) => &[Part {
                materials: ROUGH,
                amount: 1,
            }],
            Piece::Furniture(Furniture::Well) => &[Part {
                materials: ROUGH,
                amount: 4,
            }],
            Piece::Furniture(Furniture::Pump) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 3,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 2,
                },
            ],
            Piece::Furniture(Furniture::ScrewPump) => &[
                Part {
                    materials: &[material::WOOD],
                    amount: 4,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            Piece::Furniture(Furniture::Cistern) => &[Part {
                materials: ROUGH,
                amount: 6,
            }],
            Piece::Floor => &[Part {
                materials: &BUILD_MATERIALS,
                amount: 1,
            }],
            Piece::Furniture(
                Furniture::Bed
                | Furniture::Chair
                | Furniture::Table
                | Furniture::Coffin
                | Furniture::Statue
                | Furniture::Chest
                | Furniture::Wardrobe
                | Furniture::Annex,
            ) => &[],
            Piece::Furniture(Furniture::Workshop(WorkshopKind::Mechanic)) => &[
                Part {
                    materials: ROUGH,
                    amount: 2,
                },
                Part {
                    materials: &[material::METAL],
                    amount: 1,
                },
            ],
            // Every mechanism brings a made mechanism with it. The spikes
            // of a trap are metal, a bridge takes a block or a plank a tile.
            Piece::Mechanism(MechKind::Lever) => &[],
            Piece::Mechanism(MechKind::Trap | MechKind::CageTrap | MechKind::WeaponTrap) => {
                &[Part {
                    materials: &[material::METAL],
                    amount: 1,
                }]
            }
            // The stone-fall trap's roof is a block or stone; its dropped
            // stone is loaded later.
            Piece::Mechanism(MechKind::StoneFallTrap) => &[Part {
                materials: &BUILD_MATERIALS,
                amount: 1,
            }],
            // The piston's wall is one unit of any building material,
            // whatever reach is set later.
            Piece::Mechanism(MechKind::Piston) => &[Part {
                materials: &BUILD_MATERIALS,
                amount: 1,
            }],
            Piece::Mechanism(MechKind::PressurePlate) => &[Part {
                materials: &BUILD_MATERIALS,
                amount: 1,
            }],
            Piece::Mechanism(
                MechKind::StockpileSensor | MechKind::EnemySensor | MechKind::WaterSensor,
            ) => &[Part {
                materials: &[material::METAL],
                amount: 1,
            }],
            Piece::Mechanism(MechKind::Bridge) => &[Part {
                materials: &[material::BLOCK, material::WOOD],
                amount: 1,
            }],
            // Plumbing and doors are made on site, with no mechanism.
            Piece::Mechanism(MechKind::PlumbPipe) => &[Part {
                materials: ROUGH,
                amount: 1,
            }],
            Piece::Mechanism(MechKind::Floodgate) => &[
                Part {
                    materials: ROUGH,
                    amount: 1,
                },
                Part {
                    materials: &[material::WOOD],
                    amount: 1,
                },
            ],
            Piece::Mechanism(MechKind::Grate) => &[Part {
                materials: &[material::METAL],
                amount: 1,
            }],
            Piece::Mechanism(MechKind::Door | MechKind::Hatch) => &[Part {
                materials: DOOR_STUFF,
                amount: 2,
            }],
        }
    }

    /// The item the piece is set up from, of any material.
    pub fn item(self) -> Option<ItemKind> {
        match self {
            Piece::Furniture(Furniture::Bed) => Some(ItemKind::Bed),
            Piece::Furniture(Furniture::Chair) => Some(ItemKind::Chair),
            Piece::Furniture(Furniture::Table) => Some(ItemKind::Table),
            Piece::Furniture(Furniture::Coffin) => Some(ItemKind::Coffin),
            Piece::Furniture(Furniture::Statue) => Some(ItemKind::Statue),
            Piece::Furniture(Furniture::Chest) => Some(ItemKind::Chest),
            Piece::Furniture(Furniture::Wardrobe) => Some(ItemKind::Wardrobe),
            Piece::Mechanism(
                MechKind::Lever
                | MechKind::Bridge
                | MechKind::Piston
                | MechKind::Trap
                | MechKind::CageTrap
                | MechKind::StoneFallTrap
                | MechKind::WeaponTrap,
            ) => Some(ItemKind::Mechanism),
            _ => None,
        }
    }

    /// Whether some part of the piece can be made of `m`.
    pub fn takes(self, m: MaterialId) -> bool {
        let class = material::class(m);
        self.cost().iter().any(|p| p.materials.contains(&class))
    }

    /// Units the piece takes in all.
    pub fn units(self) -> u16 {
        self.cost().iter().map(|p| p.amount).sum()
    }

    pub fn code(self) -> u64 {
        match self {
            Piece::Furniture(f) => f.code(),
            Piece::Wall => u64::MAX,
            Piece::Floor => u64::MAX - 1,
            Piece::Mechanism(kind) => 200 + kind as u64,
            Piece::Stair => 300,
            Piece::Ramp => 301,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Site {
    pub piece: Piece,
    /// Units brought of each of [`BUILD_MATERIALS`].
    pub delivered: [u16; BUILD_MATERIALS.len()],
    pub builder: Option<CitizenId>,
    pub progress: u32,
    /// The item brought, for pieces set up from one.
    pub item: Option<ItemId>,
    /// The building materials builders are held to.
    pub material: Picks,
    /// The exact material brought into each of [`BUILD_MATERIALS`]' slots,
    /// 0 for none yet. A slot takes one exact material, so a wall is of
    /// granite blocks, not a mix.
    pub lead: [MaterialId; BUILD_MATERIALS.len()],
}

impl Site {
    pub(super) fn deliver(&mut self, m: MaterialId, amount: u16) {
        let i = slot(m).expect("only building material is brought");
        self.delivered[i] += amount;
        if self.lead[i] == 0 {
            self.lead[i] = m;
        }
    }

    pub fn brought(&self) -> u16 {
        self.delivered.iter().sum()
    }

    fn has(&self, part: &Part) -> u16 {
        part.materials
            .iter()
            .map(|&m| self.delivered[slot(m).expect("parts use building materials")])
            .sum()
    }

    pub fn supplied(&self) -> bool {
        self.piece.cost().iter().all(|p| self.has(p) >= p.amount) && self.wanted_item().is_none()
    }

    /// Whether builders still have stuff to bring, apart from an item.
    pub(super) fn short_of_stuff(&self) -> bool {
        self.piece.cost().iter().any(|p| self.has(p) < p.amount)
    }

    /// The kind of item the site still waits for.
    pub fn wanted_item(&self) -> Option<ItemKind> {
        self.piece.item().filter(|_| self.item.is_none())
    }

    /// A wall, floor, stair or ramp left on Any: it takes metal last, so
    /// bars stay for the forge and the benches while other stuff is there.
    fn bars_last(&self) -> bool {
        self.material == Picks::Any
            && matches!(
                self.piece,
                Piece::Wall | Piece::Floor | Piece::Stair | Piece::Ramp
            )
    }

    /// Whether a builder fetching for this site passes `m` over: all but
    /// metal when it wants metal first, metal while `other` is in reach.
    fn passes_over(&self, m: MaterialId, metal_first: bool, other: bool) -> bool {
        if metal_first {
            !material::is_bar(m)
        } else {
            other && self.bars_last() && material::is_bar(m)
        }
    }

    /// A door or hatch left on Any: it takes no metal.
    fn spares_metal(&self) -> bool {
        self.material == Picks::Any
            && matches!(
                self.piece,
                Piece::Mechanism(MechKind::Door | MechKind::Hatch)
            )
    }

    fn wants_bulk(&self) -> bool {
        BUILD_MATERIALS
            .iter()
            .any(|&m| self.wanted_in(m, true, true) > 0)
    }

    /// Units of `m` the site still takes.
    pub fn wanted(&self, m: MaterialId) -> u16 {
        self.wanted_in(m, false, true)
    }

    /// Units of `m` the site takes once nothing of the exact material it
    /// started with is left to bring, so a site is never stuck waiting.
    pub fn wanted_mixed(&self, m: MaterialId) -> u16 {
        self.wanted_in(m, false, false)
    }

    /// Units still wanted of `m`, a pile's exact material, or with `class`
    /// set of anything of the class `m` names.
    fn wanted_in(&self, m: MaterialId, class_wide: bool, keep_lead: bool) -> u16 {
        let fits = |a: MaterialId, b: MaterialId| {
            material::matches(a, b) || (class_wide && material::matches(b, a))
        };
        let class = material::class(m);
        let part = self
            .piece
            .cost()
            .iter()
            .find(|p| p.materials.contains(&class));
        if part
            .and_then(|p| self.material.for_part(p))
            .is_some_and(|only| !fits(only, m))
        {
            return 0;
        }
        if self.spares_metal() && material::is_bar(m) {
            return 0;
        }
        if keep_lead
            && slot(class).is_some_and(|i| {
                let lead = self.lead[i];
                let same_wood = class == material::WOOD && material::class(lead) == material::WOOD;
                lead != 0 && lead != m && !(class_wide && (same_wood || material::matches(m, lead)))
            })
        {
            return 0;
        }
        part.map_or(0, |p| p.amount.saturating_sub(self.has(p)))
    }

    /// What the piece is made of: the exact material of the class brought
    /// most.
    pub fn made(&self) -> MaterialId {
        let class = most_of(self.delivered);
        slot(class)
            .map(|i| self.lead[i])
            .filter(|&m| m != 0)
            .unwrap_or(class)
    }

    /// What each part of the cost was made of: the material brought most.
    fn parts_made(&self) -> Vec<MaterialId> {
        self.piece
            .cost()
            .iter()
            .map(|part| {
                part.materials
                    .iter()
                    .filter_map(|&m| slot(m))
                    .filter(|&i| self.delivered[i] > 0)
                    .max_by_key(|&i| self.delivered[i])
                    .map_or(part.materials[0], |i| match self.lead[i] {
                        0 => BUILD_MATERIALS[i],
                        lead => lead,
                    })
            })
            .collect()
    }

    /// No part over its amount and nothing outside the cost.
    fn sound(&self) -> bool {
        let cost = self.piece.cost();
        let counted: u16 = cost.iter().map(|p| self.has(p)).sum();
        counted == self.brought() && cost.iter().all(|p| self.has(p) <= p.amount)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Build {
    pub site: Pos,
    pub fetch: Option<Fetch>,
    /// An item on its way to the site. A build has at most one of a
    /// fetch and an item.
    pub item: Option<ItemFetch>,
    /// The tile below a site on a higher level the builder works from,
    /// standing on a step.
    pub up: Option<Pos>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ItemFetch {
    pub item: ItemId,
    pub carrying: bool,
}

/// A load on its way from a pile to a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fetch {
    pub from: Pos,
    pub material: MaterialId,
    pub amount: u16,
    pub carrying: bool,
}

/// The material of which a site was brought most, the first listed on a
/// tie, and blocks when nothing was.
fn most_of(delivered: [u16; BUILD_MATERIALS.len()]) -> MaterialId {
    BUILD_MATERIALS
        .into_iter()
        .zip(delivered)
        .rev()
        .filter(|&(_, n)| n > 0)
        .max_by_key(|&(_, n)| n)
        .map_or(material::BLOCK, |(m, _)| m)
}

fn slot(m: MaterialId) -> Option<usize> {
    let class = material::class(m);
    BUILD_MATERIALS.iter().position(|&b| b == class)
}

impl World {
    pub fn sites(&self) -> &std::collections::BTreeMap<Pos, Site> {
        &self.sites
    }

    /// A material a site is held to and still wants, when no unreserved pile
    /// of it is left to bring.
    pub fn site_short_of(&self, p: Pos) -> Option<MaterialId> {
        let site = self.sites.get(&p)?;
        let free = |only| {
            self.piles
                .values()
                .any(|pile| material::matches(only, pile.material) && pile.amount > pile.reserved)
        };
        site.material
            .iter()
            .find(|&m| site.wanted(m) > 0 && !free(m))
    }

    pub(super) fn fits_site(&self, p: Pos, piece: Piece) -> bool {
        self.fits_but_for_trees(p, piece)
            && self
                .standing_at(p)
                .is_none_or(|base| piece == Piece::Floor && base != p)
            && footprint(p, piece).iter().all(|&q| {
                q == p || !(self.trees.contains_key(&q) || self.fruit_tree_at(q) == Some(q))
            })
    }

    fn fits_but_for_trees(&self, p: Pos, piece: Piece) -> bool {
        self.site_ground(p, piece)
            && self.slope_fits(p, piece)
            && !self.furniture.contains_key(&p)
            && !self.mechs.contains_key(&p)
            && !self.sites.contains_key(&p)
            && !self.farms.contains_key(&p)
            && !self.planned_farms.contains(&p)
            && !self.dug_floor_ordered(p, piece)
            && self.planned_bench_over(p).is_none()
            && match piece {
                Piece::Furniture(f @ (Furniture::Workshop(_) | Furniture::Ballista)) => {
                    self.room_around(p, f)
                }
                _ => true,
            }
    }

    /// Whether a floor piece would go over a floor tile with a dig order.
    fn dug_floor_ordered(&self, p: Pos, piece: Piece) -> bool {
        piece == Piece::Floor
            && !self.replacing.contains(&p)
            && self.job_at.contains_key(&p)
            && self.map.get(p).is_some_and(|t| t.shape() == Shape::Floor)
    }

    /// A ramp needs open space above it to climb into.
    fn slope_fits(&self, p: Pos, piece: Piece) -> bool {
        piece != Piece::Ramp
            || self
                .map
                .get(p.up())
                .is_some_and(|t| t.shape() == Shape::Open)
    }

    /// Whether unreserved stuff other than metal that `site` takes lies
    /// where a walker at `at` can fetch it.
    fn other_than_metal_in_reach(&self, at: Pos, site: &Site) -> bool {
        let Some(region) = self.reach.region(&self.map, at) else {
            return false;
        };
        self.piles.iter().any(|(&p, pile)| {
            !material::is_bar(pile.material)
                && pile.amount > pile.reserved
                && site.wanted_mixed(pile.material) > 0
                && self.reach.region(&self.map, p) == Some(region)
        })
    }

    /// Wall and floor sites no builder can reach without a step.
    pub(super) fn sites_needing_steps(&self) -> usize {
        self.sites
            .iter()
            .filter(|(p, s)| {
                matches!(s.piece, Piece::Wall | Piece::Floor)
                    && self
                        .site_stands(**p)
                        .into_iter()
                        .all(|q| self.reach.region(&self.map, q).is_none())
            })
            .count()
    }

    pub(super) fn add_site(&mut self, p: Pos, piece: Piece) {
        self.add_site_of(p, piece, Picks::Any);
    }

    /// Like [`add_site`](Self::add_site), with builders bringing only
    /// the picks the piece can be made of.
    pub(super) fn add_site_of(&mut self, p: Pos, piece: Piece, picks: impl Into<Picks>) {
        if self.site_wet_and_held(p, piece) && self.fits_site(p, piece) {
            self.sites.insert(
                p,
                Site {
                    piece,
                    delivered: [0; BUILD_MATERIALS.len()],
                    builder: None,
                    progress: 0,
                    item: None,
                    material: picks.into().for_piece(piece),
                    lead: [0; BUILD_MATERIALS.len()],
                },
            );
            self.rooms_version += 1;
        }
    }

    /// A well needs water under it, a magma forge magma in reach, and a
    /// floor something to hold it.
    fn site_wet_and_held(&self, p: Pos, piece: Piece) -> bool {
        (piece != Piece::Furniture(Furniture::Well) || self.well_fits(p))
            && !matches!(piece, Piece::Furniture(f) if !self.magma_fits(p, f))
            && (piece != Piece::Floor || self.floor_held(p) || self.replacing.contains(&p))
    }

    /// Whether `piece` could be sited at `p` with no tree anywhere.
    pub(super) fn site_but_for_trees(&self, p: Pos, piece: Piece) -> bool {
        self.site_wet_and_held(p, piece) && self.fits_but_for_trees(p, piece)
    }

    /// As [`site_but_for_trees`](Self::site_but_for_trees) for a floor
    /// that only a waiting floor beside it would hold.
    pub(super) fn floor_but_for_hold(&self, p: Pos) -> bool {
        self.fits_but_for_trees(p, Piece::Floor)
    }

    /// The wall and floor tiles of the area that were planned to be swapped.
    pub fn replacing(&self) -> &std::collections::BTreeSet<Pos> {
        &self.replacing
    }

    /// A wall site on every wall and a floor site on every floor of the
    /// area that has no plan yet. Builders bring the new material to the
    /// tile, and the old wall or floor is swapped out when it is there.
    pub(super) fn plan_replace(&mut self, area: Area, material: Option<MaterialId>) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for p in area.positions() {
            let Some(tile) = self.map.get(p).filter(|t| t.revealed()) else {
                continue;
            };
            let piece = match tile.shape() {
                Shape::Wall => Piece::Wall,
                Shape::Floor => Piece::Floor,
                _ => continue,
            };
            if self.job_at.contains_key(&p)
                || self.planned_sites.contains_key(&p)
                || self.in_stairwell(p)
            {
                continue;
            }
            self.replacing.insert(p);
            self.add_site_of(p, piece, material);
            if !self.sites.contains_key(&p) {
                self.replacing.remove(&p);
            }
        }
    }

    /// A site on every free plain floor tile of the area.
    pub(super) fn plan(&mut self, area: Area, piece: Piece) {
        self.plan_of(area, piece, Picks::Any);
    }

    /// Like [`plan`](Self::plan), with builders bringing only `picks`.
    pub(super) fn plan_of(&mut self, area: Area, piece: Piece, picks: impl Into<Picks>) {
        let picks = picks.into();
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        if piece == Piece::Floor {
            self.plan_floors(area.positions(), picks.iter().next());
            return;
        }
        for p in area.positions() {
            self.order_site(p, &[piece], picks);
        }
    }

    /// Removes the sites in `area`. What was delivered goes back on the
    /// ground.
    pub(super) fn cancel_sites(&mut self, area: Area) {
        let hit: Vec<Pos> = self
            .sites
            .keys()
            .copied()
            .filter(|&p| area.contains(p))
            .collect();
        for p in hit {
            self.drop_site(p);
        }
    }

    /// Cancels a stair planned above `p` once nothing is left to stand on.
    pub(super) fn drop_stair_above_unfit(&mut self, p: Pos) {
        let above = p.up();
        if let Some(site) = self.sites.get(&above)
            && !self.site_ground(above, site.piece)
        {
            self.drop_site(above);
        }
    }

    pub(super) fn drop_site(&mut self, p: Pos) {
        let Some(site) = self.sites.get(&p).copied() else {
            return;
        };
        if let Some(cid) = site.builder {
            self.drop_build(cid);
        }
        self.sites.remove(&p);
        self.replacing.remove(&p);
        self.rooms_version += 1;
        for (i, (m, amount)) in BUILD_MATERIALS.into_iter().zip(site.delivered).enumerate() {
            let exact = if site.lead[i] != 0 { site.lead[i] } else { m };
            self.drop_goods(p, exact, amount);
        }
        if let Some(item) = site.item {
            self.place_item(item, p);
        }
    }

    /// Ends a citizen's build, releasing the site and any load. A carried
    /// load goes down where they stand.
    pub(super) fn drop_build(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get_mut(cid).expect("live");
        let Some(build) = citizen.build.take() else {
            return;
        };
        citizen.path.clear();
        let at = citizen.pos;
        if let Some(site) = self.sites.get_mut(&build.site) {
            site.builder = None;
        }
        if let Some(fetch) = build.fetch {
            self.release_fetch(at, fetch);
        }
        if let Some(f) = build.item {
            self.release_item(f.item, at, f.carrying);
        }
        self.drop_climb(cid);
    }

    /// Puts a carried load down at `at`, or frees the units a load still
    /// to be picked up reserved.
    pub(super) fn release_fetch(&mut self, at: Pos, fetch: Fetch) {
        if fetch.carrying {
            self.drop_goods(at, fetch.material, fetch.amount);
        } else if let Some(src) = self.piles.get_mut(&fetch.from) {
            src.reserved -= fetch.amount;
            self.prune(fetch.from);
        }
        self.goods_version += 1;
    }

    pub(super) fn release_builds(&mut self, affected: impl Fn(&Build) -> bool) {
        let hit: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.build.as_ref().is_some_and(&affected))
            .map(|(id, _)| id)
            .collect();
        for cid in hit {
            self.drop_build(cid);
        }
    }

    /// A load from the nearest pile from `start` of a material `want`
    /// takes some units of, at most that many, with the path to it.
    pub(super) fn supply_for(
        &mut self,
        start: Pos,
        want: impl Fn(MaterialId) -> u16,
        from: impl Fn(Pos) -> bool,
        path: &mut Vec<Pos>,
    ) -> Option<Fetch> {
        let piles = &self.piles;
        let found = self.search.best(&self.map, start, path, 0, |p| {
            let pile = piles.get(&p).filter(|_| from(p))?;
            let want = want(pile.material);
            (want > 0 && pile.amount > pile.reserved).then_some((
                0,
                (
                    pile.material,
                    (pile.amount - pile.reserved).min(want).min(CARRY),
                ),
            ))
        });
        found.map(|(from, (_, (material, amount)))| Fetch {
            from,
            material,
            amount,
            carrying: false,
        })
    }

    /// Unreserved goods by region label and material.
    pub(super) fn unreserved_by_region(&self) -> BTreeMap<(u32, MaterialId), u32> {
        let mut out = BTreeMap::new();
        for (&p, pile) in &self.piles {
            if pile.amount > pile.reserved
                && let Some(region) = self.reach.region(&self.map, p)
            {
                *out.entry((region, pile.material)).or_default() +=
                    u32::from(pile.amount - pile.reserved);
            }
        }
        out
    }

    /// Takes a reserved load off its pile and sends the citizen with it to
    /// `to`. False if `to` cannot be reached from here.
    pub(super) fn pick_up(&mut self, cid: CitizenId, fetch: Fetch, to: Pos) -> bool {
        let src = self
            .piles
            .get_mut(&fetch.from)
            .expect("reserved piles stay");
        src.amount -= fetch.amount;
        src.reserved -= fetch.amount;
        self.prune(fetch.from);
        self.goods_version += 1;
        let citizen = self.citizens.get_mut(cid).expect("live");
        let at = citizen.pos;
        let mut path = std::mem::take(&mut citizen.path);
        let found = self.search.best(&self.map, at, &mut path, 0, |p| {
            (p == to).then_some((0, ()))
        });
        self.citizens.get_mut(cid).expect("live").path = path;
        found.is_some()
    }

    pub(super) fn reserve(&mut self, fetch: Fetch) {
        self.piles.get_mut(&fetch.from).expect("found").reserved += fetch.amount;
        self.goods_version += 1;
    }

    /// Sends idle builders to sites nobody works. A supplied site gets its
    /// nearest builder. One still short looks for its nearest usable pile,
    /// and the builder nearest that pile fetches from it. Regions with no
    /// builder or no material left are skipped without a search, so a
    /// pass costs a few short searches however many sites wait.
    pub(super) fn assign_builds(&mut self) {
        if self.sites.is_empty() {
            return;
        }
        self.drop_unheld_floor_sites();
        let mut waiting = self.waiting(Labors::BUILDING);
        if waiting.is_empty() {
            return;
        }
        let mut supplies = self.unreserved_by_region();
        let mut free = self.free_items_by_region();
        let mut steps = None;
        let open: Vec<Pos> = self
            .sites
            .iter()
            .filter(|(_, s)| s.builder.is_none())
            .map(|(&p, _)| p)
            .collect();
        let mut trips = 0;
        for p in open {
            if waiting.is_empty() || trips == BUILD_TRIPS_PER_PASS {
                break;
            }
            // A site nobody may work costs no search and claims nothing.
            if !self.may_be_taken(p, &waiting) {
                continue;
            }
            let site = self.sites[&p];
            let reachable = self.site_stands(p).into_iter().find_map(|q| {
                let region = self.reach.region(&self.map, q)?;
                self.may_take(p, region, &waiting).then_some((q, region))
            });
            let (stand, region, high) = match reachable {
                Some((stand, region)) => (stand, region, None),
                None if matches!(site.piece, Piece::Wall | Piece::Floor) => {
                    let steps = steps.get_or_insert_with(|| self.free_steps());
                    match self.high_stand(p, &waiting, steps) {
                        Some((stand, region, kind)) => (stand, region, Some((stand, kind))),
                        None => continue,
                    }
                }
                None => continue,
            };
            let (meet, fetch, item) = if site.supplied() {
                (stand, None, None)
            } else if !site.wants_bulk() {
                let kind = site.wanted_item().expect("not supplied");
                if free.get(&(region, kind)).is_none_or(|&l| l == 0) {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let found = self.item_for(stand, kind, &mut path);
                self.scratch_path = path;
                let (at, item) = found.expect("the region has a free item");
                (
                    at,
                    None,
                    Some(ItemFetch {
                        item,
                        carrying: false,
                    }),
                )
            } else {
                let metal_first = self.prefers_metal(p)
                    && supplies
                        .range((region, 0)..=(region, MaterialId::MAX))
                        .any(|(&(_, m), &n)| n > 0 && material::is_bar(m));
                let other = supplies
                    .range((region, 0)..=(region, MaterialId::MAX))
                    .any(|(&(_, m), &n)| n > 0 && !material::is_bar(m) && site.wanted_mixed(m) > 0);
                let in_region = |want: &dyn Fn(MaterialId) -> u16| -> u32 {
                    supplies
                        .range((region, 0)..=(region, MaterialId::MAX))
                        .filter(|&(&(_, m), _)| want(m) > 0)
                        .map(|(_, &n)| n)
                        .sum()
                };
                let exact = |m: MaterialId| {
                    if site.passes_over(m, metal_first, other) {
                        0
                    } else {
                        site.wanted(m)
                    }
                };
                let mixed = |m: MaterialId| {
                    if site.passes_over(m, metal_first, other) {
                        0
                    } else {
                        site.wanted_mixed(m)
                    }
                };
                let mut left = in_region(&exact);
                let want: &dyn Fn(MaterialId) -> u16 = if left > 0 {
                    &exact
                } else {
                    left = in_region(&mixed);
                    &mixed
                };
                if left == 0 {
                    continue;
                }
                let mut path = std::mem::take(&mut self.scratch_path);
                let found = self.supply_for(stand, want, |_| true, &mut path);
                self.scratch_path = path;
                let fetch = found.expect("the region has unreserved material");
                (fetch.from, Some(fetch), None)
            };
            let Some((cid, path)) = self.nearest_waiting_for(p, meet, &mut waiting) else {
                continue;
            };
            trips += 1;
            if let Some((_, kind)) = high {
                steps.as_mut().expect("counted")[region as usize][kind] -= 1;
            }
            if let Some(fetch) = fetch {
                *supplies
                    .get_mut(&(region, fetch.material))
                    .expect("counted") -= u32::from(fetch.amount);
                self.reserve(fetch);
            }
            if let Some(f) = item {
                let kind = site.wanted_item().expect("not supplied");
                *free.get_mut(&(region, kind)).expect("counted") -= 1;
                self.claim_item(f.item, cid);
            }
            self.sites.get_mut(&p).expect("open").builder = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.build = Some(Build {
                site: p,
                fetch,
                item,
                up: high.map(|(stand, _)| stand),
            });
        }
    }

    /// A tile below the site on `p` where a waiting builder can stand on
    /// a free step to work it, its region, and the step's place in the count.
    fn high_stand(
        &self,
        p: Pos,
        waiting: &Waiting,
        steps: &[[u32; 2]],
    ) -> Option<(Pos, u32, usize)> {
        self.up_stands(p, MAX_LIFT).into_iter().find_map(|q| {
            let region = self.reach.region(&self.map, q)?;
            let stock = steps[region as usize];
            let up = (p.z - q.z) as u8;
            if !self.may_take(p, region, waiting) || lift_of(stock) < up {
                return None;
            }
            let kind = if up == 1 && stock[0] > 0 { 0 } else { 1 };
            Some((q, region, kind))
        })
    }

    /// Picks up, delivers, fetches again or builds for a builder at the
    /// end of a path.
    pub(super) fn work_build(&mut self, cid: CitizenId) {
        let citizen = self.citizens.get(cid).expect("live");
        let (at, build) = (citizen.pos, citizen.build.expect("called for builders"));
        let by_hand = citizen.played;
        if let Some(f) = build.item {
            self.work_build_item(cid, at, build, f);
            return;
        }
        match build.fetch {
            Some(fetch) if !fetch.carrying => {
                if at != fetch.from {
                    self.drop_build(cid);
                    return;
                }
                let to = self.build_stand_near(&build, at);
                let found = self.pick_up(cid, fetch, to);
                self.citizens.get_mut(cid).expect("live").build = Some(Build {
                    fetch: Some(Fetch {
                        carrying: true,
                        ..fetch
                    }),
                    ..build
                });
                if !found {
                    self.drop_build(cid);
                }
            }
            _ if !self.build_stands(&build).contains(&at)
                && !(by_hand && self.builds_from(at, build.site)) =>
            {
                self.drop_build(cid)
            }
            Some(fetch) => {
                let site = self
                    .sites
                    .get_mut(&build.site)
                    .expect("builds keep their site");
                site.deliver(fetch.material, fetch.amount);
                self.rooms_version += 1;
                self.citizens.get_mut(cid).expect("live").build = Some(Build {
                    fetch: None,
                    ..build
                });
            }
            None => {
                let site = self.sites[&build.site];
                if !site.wants_bulk()
                    && let Some(kind) = site.wanted_item()
                {
                    let mut path =
                        std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                    let found = self.item_for(at, kind, &mut path);
                    self.citizens.get_mut(cid).expect("live").path = path;
                    match found {
                        Some((_, item)) => {
                            self.claim_item(item, cid);
                            self.citizens.get_mut(cid).expect("live").build = Some(Build {
                                item: Some(ItemFetch {
                                    item,
                                    carrying: false,
                                }),
                                ..build
                            });
                        }
                        None => self.drop_build(cid),
                    }
                    return;
                }
                if !site.supplied() {
                    let mut path =
                        std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
                    let metal_first = self.prefers_metal(build.site) && self.metal_in_reach(at);
                    let other = self.other_than_metal_in_reach(at, &site);
                    let want = |m: MaterialId, keep_lead: bool| {
                        if site.passes_over(m, metal_first, other) {
                            0
                        } else if keep_lead {
                            site.wanted(m)
                        } else {
                            site.wanted_mixed(m)
                        }
                    };
                    let found = self
                        .supply_for(at, |m| want(m, true), |_| true, &mut path)
                        .or_else(|| self.supply_for(at, |m| want(m, false), |_| true, &mut path));
                    let citizen = self.citizens.get_mut(cid).expect("live");
                    citizen.path = path;
                    match found {
                        Some(fetch) => {
                            self.reserve(fetch);
                            self.citizens.get_mut(cid).expect("live").build = Some(Build {
                                fetch: Some(fetch),
                                ..build
                            });
                        }
                        None => self.drop_build(cid),
                    }
                    return;
                }
                if let Some(stand) = build.up
                    && !self
                        .citizens
                        .get(cid)
                        .expect("live")
                        .climb
                        .is_some_and(|k| k.up)
                {
                    let up = (build.site.z - stand.z) as u8;
                    if !self.begin_climb(cid, stand, up) {
                        self.drop_build(cid);
                    }
                    return;
                }
                let needed = self.work_ticks(cid, Labors::BUILDING, BUILD_TICKS);
                self.practice(cid, Labors::BUILDING);
                let site = self.sites.get_mut(&build.site).expect("live");
                site.progress += 1;
                if site.progress < needed {
                    return;
                }
                self.complete_site(build.site, at, build.up);
            }
        }
    }

    /// Puts up the supplied site at `pos`, worked from `at` or, up a
    /// climb, from `up`. A site that may no longer stand is given up.
    pub(super) fn complete_site(&mut self, pos: Pos, at: Pos, up: Option<Pos>) {
        let site = &self.sites[&pos];
        let (piece, item, made) = (site.piece, site.item, site.made());
        let builder = site.builder;
        let parts = site.parts_made();
        let floor = super::floor::floor_material(site);
        if piece == Piece::Floor && !self.floor_held(pos) && !self.replacing.contains(&pos) {
            self.drop_site(pos);
            return;
        }
        if piece == Piece::Floor
            && !self.replacing.contains(&pos)
            && self.seals_in(pos, Tile::new(floor, Shape::Floor), None)
        {
            self.drop_site(pos);
            return;
        }
        if let Piece::Furniture(f @ (Furniture::Workshop(_) | Furniture::Ballista)) = piece
            && (!self.room_around(pos, f) || !self.trees_in_way(pos, piece).is_empty())
        {
            self.drop_site(pos);
            return;
        }
        let landing = match piece {
            Piece::Wall if self.replacing.contains(&pos) => None,
            Piece::Wall if up.is_some() => up,
            Piece::Wall | Piece::Mechanism(MechKind::Piston) => {
                match self.landing_beside(pos) {
                    Some(landing)
                        if piece == Piece::Wall
                            && self.seals_in(
                                pos,
                                Tile::new(made, Shape::Wall).with_built(true),
                                Some(landing),
                            ) =>
                    {
                        // Raising it would shut a pocket on someone.
                        self.drop_site(pos);
                        return;
                    }
                    Some(landing) => Some(landing),
                    None => {
                        // Raising it would wall someone in.
                        self.drop_site(pos);
                        return;
                    }
                }
            }
            Piece::Furniture(_)
            | Piece::Mechanism(_)
            | Piece::Floor
            | Piece::Stair
            | Piece::Ramp => None,
        };
        self.sites.remove(&pos);
        let replaced = self.replacing.remove(&pos);
        self.rooms_version += 1;
        if let Some(cid) = builder {
            self.citizens.get_mut(cid).expect("live").build = None;
        }
        match piece {
            Piece::Furniture(furniture) => {
                self.furniture.insert(pos, furniture);
                self.free_bin(pos);
                self.add_workshop(pos, furniture);
                self.add_bin(pos, furniture);
                self.add_engine(pos, furniture);
                self.power_changed(furniture);
                if let Some(item) = item {
                    self.placed.insert(pos, item);
                    self.part_made.remove(&pos);
                } else {
                    self.part_made.insert(pos, parts);
                }
            }
            Piece::Wall if replaced => {
                self.swap_wall(pos, at, made);
            }
            Piece::Wall => self.raise_wall(pos, landing.expect("found above"), made),
            Piece::Floor => {
                if replaced {
                    self.drop_old_floor(pos);
                }
                self.lay_floor(pos, floor);
            }
            Piece::Stair | Piece::Ramp => {
                let shape = if piece == Piece::Stair {
                    Shape::Stair
                } else {
                    Shape::Ramp
                };
                self.raise_slope(pos, shape, made);
            }
            Piece::Mechanism(kind) => {
                if let Some(item) = item {
                    self.items.remove(item);
                    self.goods_version += 1;
                }
                self.install_mechanism(pos, kind);
                if matches!(kind, MechKind::Door | MechKind::Hatch) {
                    self.door_made.insert(pos, made);
                }
            }
        }
        if !self.planned_roofs.is_empty() || !self.planned_sites.is_empty() {
            self.settle_roofs();
        }
        self.events.push(Event::Built { at: pos, piece });
    }

    /// Supplies and puts up the site at `pos` at once, bringing what it
    /// lacks from nowhere. For the Debug panel.
    pub(super) fn finish_site(&mut self, pos: Pos) {
        let Some(builder) = self.sites.get(&pos).map(|s| s.builder) else {
            return;
        };
        if let Some(cid) = builder {
            self.drop_build(cid);
        }
        let site = self.sites.get_mut(&pos).expect("still there");
        for m in BUILD_MATERIALS {
            let short = site.wanted(m);
            if short > 0 {
                site.deliver(m, short);
            }
        }
        if let (Some(kind), None) = (site.piece.item(), site.item) {
            let item = self.make_item(pos, kind, material::WOOD, 0, None);
            self.lift_item(item);
            self.sites.get_mut(&pos).expect("still there").item = Some(item);
        }
        self.complete_site(pos, pos, None);
    }

    /// Picks up or delivers the item a builder fetches.
    fn work_build_item(&mut self, cid: CitizenId, at: Pos, build: Build, f: ItemFetch) {
        let item_at = self.items.get(f.item).expect("claimed items stay").at;
        if !f.carrying {
            if at != item_at {
                self.drop_build(cid);
                return;
            }
            self.lift_item(f.item);
            let mut path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            let to = self.build_stand_near(&build, at);
            let found = self.search.best(&self.map, at, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.build = Some(Build {
                item: Some(ItemFetch {
                    carrying: true,
                    ..f
                }),
                ..build
            });
            if found.is_none() {
                self.drop_build(cid);
            }
        } else if self.build_stands(&build).contains(&at) {
            let item = self.items.get_mut(f.item).expect("live");
            item.at = build.site;
            item.carrier = None;
            self.sites
                .get_mut(&build.site)
                .expect("builds keep their site")
                .item = Some(f.item);
            self.rooms_version += 1;
            self.goods_version += 1;
            self.citizens.get_mut(cid).expect("live").build = Some(Build {
                item: None,
                ..build
            });
        } else {
            self.drop_build(cid);
        }
    }

    /// Where a builder can stand to work their site.
    fn build_stands(&self, build: &Build) -> Vec<Pos> {
        match build.up {
            Some(stand) => vec![stand],
            None => self.site_stands(build.site),
        }
    }

    /// The tile of the build's site stands in the same region as `from`,
    /// or the site itself when there is none.
    fn build_stand_near(&self, build: &Build, from: Pos) -> Pos {
        match build.up {
            Some(stand) => stand,
            None => self.site_stand_near(build.site, from).unwrap_or(build.site),
        }
    }

    /// Whether turning `p` into `closed` would leave a citizen in a small
    /// pocket cut off from a bigger region. Whoever stands on `p` steps to
    /// `landing` first.
    fn seals_in(&mut self, p: Pos, closed: Tile, landing: Option<Pos>) -> bool {
        let Some(open) = self.map.get(p) else {
            return false;
        };
        let people: std::collections::BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter_map(|(_, c)| if c.pos == p { landing } else { Some(c.pos) })
            .collect();
        self.map.set(p, closed);
        let mut sealed = false;
        let mut done = std::collections::BTreeSet::new();
        for (dx, dy, dz) in (-1..=1)
            .flat_map(|dx| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| (dx, dy, dz))))
        {
            let start = p.offset(dx, dy, dz);
            if sealed || done.contains(&start) || !self.map.walkable(start) {
                continue;
            }
            let Some(before) = self
                .reach
                .region(&self.map, start)
                .map(|r| self.reach.size_of(r))
            else {
                continue;
            };
            let mut seen = std::collections::BTreeSet::from([start]);
            let mut stack = vec![start];
            while let Some(q) = stack.pop() {
                if seen.len() > POCKET_TILES {
                    break;
                }
                for_each_step(&self.map, q, |n| {
                    if seen.insert(n) {
                        stack.push(n);
                    }
                });
            }
            let shut = seen.len() <= POCKET_TILES && seen.len() * 2 < before as usize;
            sealed = shut && seen.iter().any(|q| people.contains(q));
            done.extend(seen);
        }
        self.map.set(p, open);
        sealed
    }

    /// The nearest tile someone standing on `p` can step to.
    pub(super) fn landing_beside(&mut self, p: Pos) -> Option<Pos> {
        let mut path = std::mem::take(&mut self.scratch_path);
        let map = &self.map;
        let landing = self
            .search
            .best(map, p, &mut path, 0, |q| {
                (q != p && map.walkable(q)).then_some((0, ()))
            })
            .map(|(q, _)| q);
        self.scratch_path = path;
        landing
    }

    /// Turns the tile at `p` into a stair or ramp of whatever the builders
    /// brought most of.
    fn raise_slope(&mut self, p: Pos, shape: Shape, made: MaterialId) {
        if self.job_at.contains_key(&p) {
            self.cancel(Area::single(p));
        }
        self.map.set(p, Tile::new(made, shape));
        // The one who made it sees what is next to it, as a digger does.
        self.map
            .reveal_from(std::iter::once(p).chain(super::neighbours_3d(p)));
        self.reach.link(&self.map, p);
        self.reach_version += 1;
    }

    /// Swaps the wall at `p` for one of `made`. What the old wall yields
    /// drops at `at`, where the builder stands.
    fn swap_wall(&mut self, p: Pos, at: Pos, made: MaterialId) {
        let old = self.map.get(p).expect("sites are inside the map");
        if let Some(goods) = material::dug(old.material()) {
            self.drop_goods(at, goods, 1);
        }
        self.map.set(
            p,
            Tile::new(made, Shape::Wall)
                .with_revealed(true)
                .with_built(true),
        );
        self.reach_version += 1;
    }

    /// Whether a deconstruct order has something to take down at `p`: a
    /// built wall, a floor, stair or ramp of building material, or what
    /// stands on a floor. Natural rock is dug instead.
    pub(super) fn can_take_down(&self, p: Pos) -> bool {
        let Some(tile) = self.map.get(p) else {
            return false;
        };
        match tile.shape() {
            Shape::Wall => tile.built(),
            Shape::Floor => {
                self.furniture.contains_key(&p)
                    || self.mechs.contains_key(&p)
                    || built_stuff(tile.material())
            }
            Shape::Stair | Shape::Ramp => built_stuff(tile.material()),
            _ => false,
        }
    }

    /// Takes down what a deconstruct order is on at `p`, finishing at the
    /// first of: what stands on the floor, or the wall, floor, stair or
    /// ramp itself. The material drops as goods, as a swapped wall's does.
    pub(super) fn take_down(&mut self, p: Pos, worker: CitizenId) {
        if !self.can_take_down(p) {
            return;
        }
        let tile = self.map.get(p).expect("checked above");
        let m = tile.material();
        match tile.shape() {
            Shape::Floor if self.furniture.contains_key(&p) => {
                let anchor = self.anchor_at(p);
                // A piece set up from an item gets that item back from
                // drop_furniture, so only one made of parts drops them.
                if !self.placed.contains_key(&anchor)
                    && let Some(&furniture) = self.furniture.get(&anchor)
                {
                    let parts = self.part_made.remove(&anchor).unwrap_or_default();
                    let cost = Piece::Furniture(furniture).cost();
                    for (i, part) in cost.iter().enumerate() {
                        let m = parts.get(i).copied().unwrap_or(part.materials[0]);
                        self.drop_goods(anchor, m, part.amount);
                    }
                }
                self.drop_furniture(p);
            }
            Shape::Floor if self.mechs.contains_key(&p) => {
                let kind = self.mechs.get(&p).expect("checked above").kind();
                let made = self.door_made.remove(&p);
                self.drop_mechanism(p);
                match made {
                    Some(made) if matches!(kind, MechKind::Door | MechKind::Hatch) => {
                        self.drop_goods(p, made, 1);
                    }
                    _ => self.drop_parts(p, Piece::Mechanism(kind)),
                }
            }
            Shape::Floor => {
                let at = self.citizens.get(worker).expect("live").pos;
                self.map.set(p, Tile::new(material::AIR, Shape::Open));
                self.step_aside_from(p, worker);
                self.displace_goods(p, at);
                self.drop_goods(at, m, 1);
            }
            shape => {
                let amount = if shape == Shape::Wall { 1 } else { 2 };
                let floor = Tile::new(material::STONE, Shape::Floor).with_revealed(true);
                self.map.set(p, floor);
                self.drop_built(p, m, amount);
            }
        }
        self.rooms_version += 1;
    }

    /// Drops the first material of each part of `piece`'s cost at `p`.
    fn drop_parts(&mut self, p: Pos, piece: Piece) {
        for part in piece.cost() {
            self.drop_goods(p, part.materials[0], part.amount);
        }
    }

    /// Drops `amount` of what a wall or slope of `m` was built from.
    fn drop_built(&mut self, p: Pos, m: MaterialId, amount: u16) {
        let goods = material::dug(m).unwrap_or(if material::class(m) == material::WOOD {
            m
        } else {
            material::BLOCK
        });
        self.drop_goods(p, goods, amount);
    }

    /// Drops the old floor at `p` as goods when it was built of a building
    /// material, before a new one is laid.
    fn drop_old_floor(&mut self, p: Pos) {
        let old = self.map.get(p).expect("sites are inside the map");
        let m = old.material();
        if BUILD_MATERIALS.contains(&m)
            || material::wood_kind(m).is_some()
            || material::block_stone(m).is_some()
            || material::is_bar(m)
        {
            self.drop_goods(p, m, 1);
        }
    }

    /// Turns the floor at `p` into a wall of `made`. Anyone on it steps to
    /// `landing`, and so do the goods there.
    fn raise_wall(&mut self, p: Pos, landing: Pos, made: MaterialId) {
        self.close_tile(p, Tile::new(made, Shape::Wall).with_built(true), landing);
    }

    /// Turns the walkable tile at `p` into `closed`, which nobody can
    /// stand in. Anyone on it steps to `landing`, and so do the goods there.
    pub(super) fn close_tile(&mut self, p: Pos, closed: Tile, landing: Pos) {
        self.close_tile_unlinked(p, closed, landing);
        self.reach.rebuild(&self.map);
    }

    /// [`Self::close_tile`] for one tile of a batch: the walk regions are
    /// stale until the caller rebuilds them, so nothing here reads them.
    pub(super) fn close_tile_unlinked(&mut self, p: Pos, closed: Tile, landing: Pos) {
        if self.job_at.contains_key(&p) {
            self.cancel(Area::single(p));
        }
        self.map.set(p, closed);
        self.drain_tile(p);
        self.smother(p);
        self.map.reveal_from([p]);
        for index in 0..self.citizens.slot_count() {
            let Some(cid) = self.citizens.id_at(index) else {
                continue;
            };
            if self.citizens.get(cid).expect("live").pos == p {
                self.citizens.get_mut(cid).expect("live").pos = landing;
                self.abandon(cid);
            }
        }
        self.displace_goods(p, landing);
        self.displace_animals(p, landing);
        self.reach_version += 1;
        #[cfg(test)]
        if crate::reach::probe::EACH_TILE.get() {
            self.reach.rebuild(&self.map);
        }
    }

    /// Sites on free plain floor with sound supplies, each builder and
    /// site pointing at each other.
    pub(super) fn sites_consistent(&self) -> Result<(), Pos> {
        for (&p, site) in &self.sites {
            let on_floor = self.site_ground(p, site.piece);
            let supplies = site.sound();
            let builder = site.builder.is_none_or(|cid| {
                self.citizens
                    .get(cid)
                    .and_then(|c| c.build)
                    .is_some_and(|b| b.site == p)
            });
            if !on_floor
                || self.furniture.contains_key(&p)
                || self.mechs.contains_key(&p)
                || !supplies
                || !builder
            {
                return Err(p);
            }
        }
        for (cid, c) in self.citizens.iter() {
            let Some(b) = c.build else { continue };
            let site = self.sites.get(&b.site);
            let fits = site.is_some_and(|s| {
                s.builder == Some(cid)
                    && b.fetch
                        .is_none_or(|f| f.amount > 0 && f.amount <= s.wanted_mixed(f.material))
            });
            if !fits {
                return Err(b.site);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::testkit::{self, Z, hall};
    use crate::{Area, Command, WorkshopKind};

    #[test]
    fn a_bench_needs_room_for_all_of_its_tiles() {
        let w = hall();
        let bench = Piece::Furniture(Furniture::Workshop(WorkshopKind::Carpenter));
        assert!(w.fits_site(Pos::new(10, 8, Z), bench));
        assert!(!w.fits_site(Pos::new(39, 8, Z), bench));
        assert!(w.fits_site(Pos::new(39, 8, Z), Piece::Furniture(Furniture::Bed)));
    }

    #[test]
    fn a_piece_takes_the_materials_its_cost_lists() {
        let door = Piece::Mechanism(MechKind::Door);
        assert!(Piece::Wall.takes(material::STONE));
        assert!(Piece::Wall.takes(material::METAL));
        assert!(!Piece::Wall.takes(material::FOOD));
        assert!(door.takes(material::WOOD));
        assert!(!door.takes(material::STONE));
    }

    #[test]
    fn a_site_whose_first_stone_ran_out_takes_another_stone() {
        let mut delivered = [0; BUILD_MATERIALS.len()];
        delivered[slot(material::STONE).unwrap()] = 1;
        let mut lead = [0; BUILD_MATERIALS.len()];
        lead[slot(material::STONE).unwrap()] = material::BASALT;
        let site = Site {
            piece: Piece::Stair,
            delivered,
            builder: None,
            progress: 0,
            item: None,
            material: Picks::Any,
            lead,
        };
        assert_eq!(site.wanted(material::BASALT), 1);
        assert_eq!(site.wanted(material::GRANITE), 0, "basalt first");
        assert_eq!(site.wanted_mixed(material::GRANITE), 1);
        assert_eq!(site.made(), material::BASALT);
        let picked = Site {
            material: Picks::One(material::BASALT),
            ..site
        };
        assert_eq!(picked.wanted_mixed(material::GRANITE), 0, "a pick holds");
    }

    #[test]
    fn a_site_limited_to_one_material_wants_only_it() {
        let mut site = Site {
            piece: Piece::Wall,
            delivered: [0; BUILD_MATERIALS.len()],
            builder: None,
            progress: 0,
            item: None,
            material: Picks::One(material::WOOD),
            lead: [0; BUILD_MATERIALS.len()],
        };
        assert_eq!(site.wanted(material::WOOD), 1);
        assert_eq!(site.wanted(material::STONE), 0);
        site.material = Picks::Any;
        assert_eq!(site.wanted(material::STONE), 1);
        assert_eq!(site.wanted(material::WOOD), 1);
    }

    #[test]
    fn a_wall_on_any_takes_metal_last_unless_metal_is_asked_first() {
        let site = Site {
            piece: Piece::Wall,
            delivered: [0; BUILD_MATERIALS.len()],
            builder: None,
            progress: 0,
            item: None,
            material: Picks::Any,
            lead: [0; BUILD_MATERIALS.len()],
        };
        assert!(site.passes_over(material::METAL, false, true));
        assert!(
            !site.passes_over(material::METAL, false, false),
            "only metal left"
        );
        assert!(!site.passes_over(material::STONE, false, true));
        assert!(!site.passes_over(material::METAL, true, true));
        assert!(site.passes_over(material::STONE, true, true));
        let picked = Site {
            material: Picks::One(material::METAL),
            ..site
        };
        assert!(
            !picked.passes_over(material::METAL, false, true),
            "metal picked"
        );
        let bed = Site {
            piece: Piece::Furniture(Furniture::Bed),
            ..site
        };
        assert!(!bed.passes_over(material::METAL, false, true));
    }

    #[test]
    fn a_site_keeps_a_material_only_if_its_piece_takes_it() {
        let mut w = hall();
        let (a, b) = (Pos::new(10, 8, Z), Pos::new(12, 8, Z));
        w.add_site_of(a, Piece::Wall, Some(material::WOOD));
        w.add_site_of(b, Piece::Mechanism(MechKind::Door), Some(material::STONE));
        assert_eq!(w.sites[&a].material, Picks::One(material::WOOD));
        assert_eq!(w.sites[&b].material, Picks::Any);
    }

    #[test]
    fn placing_a_build_item_on_its_site_bumps_the_room_and_goods_versions_once() {
        let mut w = hall();
        let (site, from) = (Pos::new(10, 8, Z), Pos::new(3, 3, Z));
        let cid = testkit::citizen(&mut w, 3, 3);
        let item = w.make_item(from, ItemKind::Mechanism, material::WOOD, 0, None);
        w.add_site_of(site, Piece::Mechanism(MechKind::Lever), None);
        let stand = w.site_stands(site)[0];
        w.citizens.get_mut(cid).unwrap().pos = stand;
        let carry = ItemFetch {
            item,
            carrying: true,
        };
        let build = Build {
            site,
            fetch: None,
            item: Some(carry),
            up: None,
        };
        w.citizens.get_mut(cid).unwrap().build = Some(build);
        let (rooms, goods) = (w.rooms_version, w.goods_version);
        w.work_build(cid);
        assert_eq!(w.sites[&site].item, Some(item));
        assert_eq!(w.rooms_version, rooms + 1, "the site holds its item");
        assert_eq!(w.goods_version, goods + 1, "the item left the goods");
    }

    #[test]
    fn a_mechanism_built_from_an_item_uses_it_up_and_bumps_the_goods_version() {
        let mut w = hall();
        let site = Pos::new(10, 8, Z);
        let cid = testkit::citizen(&mut w, 3, 3);
        let item = w.make_item(
            Pos::new(3, 3, Z),
            ItemKind::Mechanism,
            material::WOOD,
            0,
            None,
        );
        w.add_site_of(site, Piece::Mechanism(MechKind::Lever), None);
        let stand = w.site_stands(site)[0];
        w.citizens.get_mut(cid).unwrap().pos = stand;
        w.sites.get_mut(&site).unwrap().item = Some(item);
        w.sites.get_mut(&site).unwrap().builder = Some(cid);
        w.citizens.get_mut(cid).unwrap().build = Some(Build {
            site,
            fetch: None,
            item: None,
            up: None,
        });
        let goods = w.goods_version;
        for _ in 0..1000 {
            if !w.sites.contains_key(&site) {
                break;
            }
            w.work_build(cid);
        }
        assert!(!w.sites.contains_key(&site), "built");
        assert!(w.items.get(item).is_none(), "the item was used up");
        assert_eq!(w.goods_version, goods + 1);
    }

    #[test]
    fn a_site_is_short_only_when_no_free_pile_of_its_material_is_left() {
        let mut w = hall();
        let p = Pos::new(10, 8, Z);
        let pile = Pos::new(3, 3, Z);
        w.add_site_of(p, Piece::Wall, Some(material::BLOCK));
        assert_eq!(w.site_short_of(p), Some(material::BLOCK));
        w.drop_goods(pile, material::STONE, 5);
        assert_eq!(w.site_short_of(p), Some(material::BLOCK), "other goods");
        w.drop_goods(pile, material::BLOCK, 2);
        assert_eq!(w.site_short_of(p), None);
        let block = *w
            .piles
            .iter()
            .find(|(_, pile)| pile.material == material::BLOCK)
            .map(|(p, _)| p)
            .unwrap();
        w.piles.get_mut(&block).unwrap().reserved = 2;
        assert_eq!(w.site_short_of(p), Some(material::BLOCK), "all spoken for");
        w.piles.get_mut(&block).unwrap().reserved = 1;
        assert_eq!(w.site_short_of(p), None);
        w.sites.get_mut(&p).unwrap().delivered[slot(material::BLOCK).unwrap()] = 1;
        assert_eq!(w.site_short_of(p), None, "nothing more is wanted");
    }

    #[test]
    fn a_floor_over_soil_goes_on_bare_soil_only() {
        let mut w = hall();
        let p = Pos::new(10, 8, Z);
        assert!(!w.site_ground(p, Piece::Floor), "a rock floor");
        for kind in [material::SOIL, material::MUD, material::CAVERN_UPPER] {
            w.map
                .set(p, Tile::new(kind, Shape::Floor).with_revealed(true));
            assert!(w.site_ground(p, Piece::Floor), "{kind}");
        }
        for kind in BUILD_MATERIALS {
            w.map
                .set(p, Tile::new(kind, Shape::Floor).with_revealed(true));
            assert!(!w.site_ground(p, Piece::Floor), "built of {kind}");
        }
        assert!(w.site_ground(p, Piece::Furniture(Furniture::Bed)));
    }

    #[test]
    fn a_dig_order_on_soil_keeps_a_floor_off_it() {
        let mut w = hall();
        let p = Pos::new(10, 8, Z);
        w.map.set(
            p,
            Tile::new(material::SOIL, Shape::Floor).with_revealed(true),
        );
        assert!(w.fits_site(p, Piece::Floor));
        w.submit(crate::Command::Designate {
            area: Area::single(p),
            order: crate::DigOrder::new(crate::DigKind::Channel),
        });
        w.apply_pending();
        assert!(!w.fits_site(p, Piece::Floor));
        assert!(w.fits_site(p, Piece::Furniture(Furniture::Bed)));
        w.replacing.insert(p);
        assert!(w.fits_site(p, Piece::Floor), "a swap is its own plan");
    }

    #[test]
    fn a_floor_roofs_a_tree_through_an_upper_level_but_not_over_its_base() {
        let mut w = hall();
        let p = Pos::new(10, 8, Z);
        w.map.set(
            p,
            Tile::new(material::SOIL, Shape::Floor).with_revealed(true),
        );
        w.map.set(
            p.up(),
            Tile::new(material::STONE, Shape::Open).with_revealed(true),
        );
        assert!(w.fits_site(p, Piece::Floor), "bare soil");
        w.trees.insert(
            p,
            crate::world::trees::Tree {
                growth: crate::world::trees::GROWN_AT,
                marked: false,
                feller: None,
            },
        );
        assert_eq!(w.tree_levels(p), 2);
        assert!(!w.fits_site(p, Piece::Floor), "the base is the tree's");
        assert!(
            w.fits_site(p.up(), Piece::Floor),
            "a roof through the trunk"
        );
    }

    fn put(w: &mut World, p: Pos, shape: Shape) {
        w.map
            .set(p, Tile::new(material::STONE, shape).with_revealed(true));
    }

    #[test]
    fn open_air_takes_a_stair_from_the_stair_under_it_or_over_it() {
        let mut w = hall();
        let p = Pos::new(3, 3, Z + 3);
        put(&mut w, p, Shape::Open);
        assert!(!w.site_ground(p, Piece::Stair), "nothing to hang from");
        put(&mut w, p.down(), Shape::Stair);
        assert!(w.site_ground(p, Piece::Stair));
        put(&mut w, p.down(), Shape::Wall);
        put(&mut w, p.up(), Shape::Stair);
        assert!(w.site_ground(p, Piece::Stair), "hung from above");
        assert!(!w.site_ground(p, Piece::Wall));
        put(&mut w, p.up(), Shape::Floor);
        assert!(!w.site_ground(p, Piece::Stair));
    }

    #[test]
    fn a_stair_site_is_also_worked_from_the_stair_over_it() {
        let mut w = hall();
        let p = Pos::new(3, 3, Z);
        w.add_site(p, Piece::Stair);
        assert!(w.sites.contains_key(&p));
        put(&mut w, p.up(), Shape::Floor);
        assert_eq!(w.site_stands(p), vec![p]);
        put(&mut w, p.up(), Shape::Stair);
        assert_eq!(w.site_stands(p), vec![p, p.up()]);
        let q = Pos::new(8, 3, Z);
        w.add_site(q, Piece::Floor);
        put(&mut w, q.up(), Shape::Stair);
        assert_eq!(w.site_stands(q), vec![q], "only stairs hang from stairs");
    }

    #[test]
    fn a_new_stair_shows_the_tiles_next_to_it() {
        let mut w = hall();
        let p = Pos::new(20, 8, Z);
        let below = p.down();
        w.map.set(below, Tile::new(material::STONE, Shape::Floor));
        assert!(!w.map.get(below).unwrap().revealed());
        w.raise_slope(p, Shape::Stair, material::STONE);
        assert!(w.map.get(below).unwrap().revealed());
        assert!(w.map.get(p).unwrap().revealed());
    }

    fn carved(rows: &[String]) -> World {
        let mut map = crate::Map::new(4, 4, 1, Tile::new(material::STONE, Shape::Wall));
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                if c != '#' {
                    let p = Pos::new(x as i32, y as i32, Z);
                    map.set(p, Tile::new(material::STONE, Shape::Floor));
                }
            }
        }
        World::new(map)
    }

    fn rows(rows: &[&str], outer: usize, outer_row: usize) -> Vec<String> {
        let mut out: Vec<String> = rows.iter().map(|r| r.to_string()).collect();
        out[outer_row].push_str(&".".repeat(outer));
        out
    }

    fn wall_at(w: &mut World, p: Pos, landing: Option<Pos>, at: &[(i32, i32)]) -> bool {
        for &(x, y) in at {
            w.add_citizen(Pos::new(x, y, Z), None);
        }
        w.seals_in(p, Tile::new(material::STONE, Shape::Wall), landing)
    }

    #[test]
    fn a_wall_that_shuts_a_citizen_in_a_small_pocket_is_refused() {
        let p = Pos::new(2, 0, Z);
        let west = |outer| rows(&["..p", "..#"], outer, 0);
        let pocket = [(0, 0)];
        assert!(wall_at(&mut carved(&west(4)), p, None, &pocket));
        assert!(
            !wall_at(&mut carved(&west(3)), p, None, &pocket),
            "the pocket must be less than half of what it was part of"
        );
        assert!(!wall_at(&mut carved(&west(5)), p, None, &[(8, 0)]));
        assert!(!wall_at(&mut carved(&west(5)), p, None, &[]));
        let north = rows(&["..#", "..#", ".##", ""], 5, 3);
        assert!(wall_at(
            &mut carved(&north),
            Pos::new(0, 2, Z),
            None,
            &pocket
        ));
        let five = rows(&["...p", "..##"], 20, 0);
        assert!(
            !wall_at(&mut carved(&five), Pos::new(3, 0, Z), None, &pocket),
            "five tiles are a room"
        );
    }

    #[test]
    fn who_stands_on_the_wall_is_counted_where_they_step_to() {
        let p = Pos::new(2, 0, Z);
        let on_it = [(2, 0)];
        let w = || carved(&rows(&["..p", "..#"], 5, 0));
        assert!(wall_at(&mut w(), p, Some(Pos::new(1, 0, Z)), &on_it));
        assert!(!wall_at(&mut w(), p, Some(Pos::new(3, 0, Z)), &on_it));
        assert!(!wall_at(&mut w(), p, None, &on_it));
    }

    /// A ramp up to a small loft with the open air over the ramp at (10, 8):
    /// a floor there cuts the loft off from the ground. One citizen stands
    /// in the loft and the floor site has all it needs.
    fn loft(tiles: &[(i32, i32)]) -> (World, Pos) {
        let mut map = crate::Map::new(4, 4, 1, Tile::new(material::STONE, Shape::Wall));
        for y in 0..16 {
            for x in 0..40 {
                map.set(
                    Pos::new(x, y, Z),
                    Tile::new(material::STONE, Shape::Floor).with_revealed(true),
                );
            }
        }
        map.set(
            Pos::new(10, 8, Z),
            Tile::new(material::STONE, Shape::Ramp).with_revealed(true),
        );
        let site = Pos::new(10, 8, Z + 1);
        map.set(
            site,
            Tile::new(material::STONE, Shape::Open).with_revealed(true),
        );
        for &(x, y) in tiles {
            map.set(
                Pos::new(x, y, Z + 1),
                Tile::new(material::STONE, Shape::Floor).with_revealed(true),
            );
        }
        let mut w = World::new(map);
        let (x, y) = tiles[tiles.len() - 1];
        w.add_citizen(Pos::new(x, y, Z + 1), None);
        w.add_site_of(site, Piece::Floor, None);
        assert!(w.sites.contains_key(&site), "the floor is planned");
        w.sites.get_mut(&site).unwrap().delivered[slot(material::STONE).unwrap()] = 9;
        (w, site)
    }

    fn work(w: &mut World, ticks: u32) {
        for _ in 0..ticks {
            w.step();
        }
    }

    #[test]
    fn a_floor_that_would_cut_a_loft_off_is_dropped_unbuilt() {
        let (mut w, site) = loft(&[(11, 8), (12, 8), (12, 9)]);
        work(&mut w, BUILD_TICKS * 3);
        assert!(!w.sites.contains_key(&site), "the plan is dropped");
        assert_eq!(w.map.get(site).unwrap().shape(), Shape::Open);
    }

    #[test]
    fn a_floor_that_leaves_a_room_is_built() {
        let (mut w, site) = loft(&[(11, 8), (12, 8), (11, 9), (12, 9)]);
        work(&mut w, BUILD_TICKS * 3);
        assert_eq!(w.map.get(site).unwrap().shape(), Shape::Floor);
    }

    #[test]
    fn a_swap_floor_is_built_whatever_it_cuts_off() {
        let (mut w, site) = loft(&[(11, 8), (12, 8), (12, 9)]);
        w.replacing.insert(site);
        work(&mut w, BUILD_TICKS * 3);
        assert_eq!(w.map.get(site).unwrap().shape(), Shape::Floor);
    }

    #[test]
    fn the_pocket_is_found_whichever_side_of_the_wall_it_is_on() {
        let outer = 6;
        let east = vec![format!("{}p..", ".".repeat(outer)), "#".repeat(outer + 3)];
        let p = Pos::new(outer as i32, 0, Z);
        let pocket = [(outer as i32 + 1, 0)];
        assert!(wall_at(&mut carved(&east), p, None, &pocket));
    }

    #[test]
    fn a_swap_floor_with_nothing_to_hold_it_is_still_built() {
        let mut map = crate::Map::new(4, 4, 1, Tile::new(material::STONE, Shape::Wall));
        let site = Pos::new(10, 8, Z + 1);
        for p in [site.down(), site] {
            map.set(
                p,
                Tile::new(material::STONE, Shape::Floor).with_revealed(true),
            );
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            map.set(
                site.offset(dx, dy, 0),
                Tile::new(material::STONE, Shape::Open).with_revealed(true),
            );
        }
        let mut w = World::new(map);
        w.add_citizen(site, None);
        w.replacing.insert(site);
        w.add_site_of(site, Piece::Floor, None);
        assert!(w.sites.contains_key(&site) && !w.floor_held(site));
        w.sites.get_mut(&site).unwrap().delivered[slot(material::WOOD).unwrap()] = 9;
        work(&mut w, BUILD_TICKS * 3);
        assert_eq!(w.map.get(site).unwrap().material(), material::WOOD);
    }

    /// Walls planned at each `x`, and stone for `loads` of them.
    fn walls(w: &mut World, xs: &[i32], loads: u16) {
        for &x in xs {
            w.add_site(Pos::new(x, 10, Z), Piece::Wall);
        }
        let want = w.sites[&Pos::new(xs[0], 10, Z)].wanted(material::STONE);
        assert!(w.add_goods(Pos::new(20, 2, Z), material::STONE, want * loads));
    }

    #[test]
    fn walls_nobody_may_build_cost_no_search_for_their_stone() {
        let (mut w, _) = testkit::held_east();
        walls(&mut w, &[10, 12, 14], 3);
        w.assign_builds();
        assert_eq!(w.take_search_visits().len(), 0);
    }

    #[test]
    fn a_load_nobody_may_carry_to_a_wall_is_left_for_the_next() {
        let (mut w, cid) = testkit::held_east();
        walls(&mut w, &[10, 32], 1);
        assert!(w.add_goods(Pos::new(20, 2, Z), material::STONE, 1));
        w.assign_builds();
        assert_eq!(
            w.citizens.get(cid).unwrap().build.unwrap().site,
            Pos::new(32, 10, Z)
        );
        assert_eq!(w.take_search_visits().len(), 2);
    }

    /// The soak's crash: the count is already less than the pile offers.
    #[test]
    fn two_sites_that_each_want_most_of_one_pile_do_not_count_below_zero() {
        let (mut w, cid) = testkit::held_east();
        let smelter = Piece::Furniture(Furniture::Workshop(WorkshopKind::Smelter));
        for x in [10, 32] {
            w.add_site(Pos::new(x, 10, Z), smelter);
        }
        assert!(w.add_goods(Pos::new(20, 2, Z), material::STONE, 4));
        w.assign_builds();
        assert_eq!(
            w.citizens.get(cid).unwrap().build.unwrap().site,
            Pos::new(32, 10, Z)
        );
    }

    #[test]
    fn a_bed_nobody_may_place_is_left_for_the_next() {
        let (mut w, cid) = testkit::held_east();
        let bed = Piece::Furniture(Furniture::Bed);
        for x in [10, 32] {
            w.add_site(Pos::new(x, 10, Z), bed);
        }
        w.make_item(Pos::new(20, 2, Z), ItemKind::Bed, material::WOOD, 0, None);
        w.assign_builds();
        assert_eq!(
            w.citizens.get(cid).unwrap().build.unwrap().site,
            Pos::new(32, 10, Z)
        );
    }

    #[test]
    fn a_step_nobody_may_climb_is_left_for_the_next_wall() {
        let (mut w, cid) = testkit::held_east();
        let up = Pos::new(32, 10, Z + 1);
        for p in [Pos::new(10, 10, Z + 1), up] {
            w.add_site(p, Piece::Wall);
        }
        let want = w.sites[&up].wanted(material::STONE);
        assert!(w.add_goods(Pos::new(20, 2, Z), material::STONE, want * 2));
        w.make_item(Pos::new(20, 3, Z), ItemKind::Stool, material::WOOD, 0, None);
        w.assign_builds();
        assert_eq!(w.citizens.get(cid).unwrap().build.unwrap().site, up);
    }

    #[test]
    fn every_wall_somebody_may_build_gets_a_builder() {
        let (mut w, _) = testkit::held_east();
        let second = testkit::citizen(&mut w, 4, 4);
        w.submit(Command::AssignBurrow {
            citizen: second,
            burrow: Some(0),
        });
        w.apply_pending();
        walls(&mut w, &[32, 36], 2);
        w.assign_builds();
        assert!(w.sites.values().all(|s| s.builder.is_some()));
    }

    #[test]
    fn walls_past_the_last_one_somebody_may_build_are_not_searched_for() {
        let (mut w, cid) = testkit::held_east();
        let idle = testkit::citizen(&mut w, 4, 4);
        w.submit(Command::AddBurrow);
        w.submit(Command::AssignBurrow {
            citizen: idle,
            burrow: Some(1),
        });
        w.submit(Command::PaintBurrow {
            burrow: 1,
            area: Area::new(Pos::new(0, 14, Z), Pos::new(1, 15, Z)),
            on: true,
        });
        w.apply_pending();
        let (first, late) = (Pos::new(32, 10, Z), Pos::new(36, 10, Z));
        walls(&mut w, &[first.x, late.x], 2);
        w.submit(Command::PaintBurrow {
            burrow: 0,
            area: Area::single(late),
            on: false,
        });
        w.apply_pending();
        w.assign_builds();
        assert_eq!(w.citizens.get(cid).unwrap().build.unwrap().site, first);
        assert_eq!(w.take_search_visits().len(), 2);
    }
}
