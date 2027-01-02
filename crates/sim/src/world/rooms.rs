//! Beds and the zones that make them usable. A bedroom belongs to one
//! citizen, given by the housing policy or by hand. A dormitory's beds
//! are shared, one sleeper each. Beds outside both are
//! not slept in, and citizens without a bed sleep on the ground.

use std::collections::{BTreeMap, BTreeSet};

use super::{CitizenId, WorkshopKind, World};
use crate::{Area, Id, Need, Piece, Pos, Shape};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Furniture {
    Bed,
    Workshop(WorkshopKind),
    /// Set up from a chair item.
    Chair,
    /// Set up from a table item.
    Table,
    /// Draws on water below. See [`super::WELL_REACH`].
    Well,
    /// Holds rotted food and turns it into fertilizer and soil. See
    /// [`super::compost`].
    CompostBin,
    /// A shrine where people leave offerings to their gods. See
    /// [`super::faith`].
    OfferingPlace,
    /// A tile of a bench or a ballista other than its middle tile. See
    /// [`Furniture::footprint`].
    Annex,
    /// Where a trade caravan waits. See [`super::trade`].
    Depot,
    /// Shelves for books. See [`BOOKCASE_CAPACITY`].
    Bookcase,
    /// Where weapons wait for the army. See [`super::arms`].
    WeaponRack,
    /// Where armour waits for the army. See [`super::arms`].
    ArmorStand,
    /// A straw target for archery practice. See [`super::squads`].
    ArcheryTarget,
    /// Shoots a straight line at raiders. See [`super::engines`].
    Ballista,
    /// Lobs stone at raiders far off. See [`super::engines`].
    Catapult,
    /// Carries power along a line. See [`super::power`].
    Axle,
    /// Carries power, and turns it round a corner. See [`super::power`].
    Gear,
    /// Gives power from water running beside it. See [`super::power`].
    WaterWheel,
    /// Gives power from the wind. See [`super::power`].
    Windmill,
    /// Gives power while a fed animal walks it. See [`super::power`].
    Treadmill,
    /// Takes power and does nothing with it, to try a network.
    Motor,
    /// Lifts water one level, taking 5 units of power. See [`super::pump`].
    Pump,
    /// Lifts water slowly on 2 units of power, or turned by hand. See
    /// [`super::pump`].
    ScrewPump,
    /// Stores pumped water and acts as a well. See [`super::pump`].
    Cistern,
    /// Blows a forge or smelter beside it faster, when powered. See
    /// [`super::mills`].
    Bellows,
    /// Carries one stack of goods a tile the way it faces: 0 east, 1 west,
    /// 2 south, 3 north. See [`super::belts`].
    Belt(u8),
    /// Drops goods one level down. See [`super::belts`].
    Chute,
    /// A shaft tile that carries citizens and carts between levels when
    /// powered. See [`super::carts`].
    Lift,
    /// A tile of track a cart rolls along, pushed by a citizen. See
    /// [`super::carts`].
    Track,
    /// A tile of track that moves a cart itself on power. See
    /// [`super::carts`].
    MotorTrack,
    /// Where a cart stops and unloads into the stockpile beside it. See
    /// [`super::carts`].
    TrackStop,
    /// Set up from a coffin item. In a tomb it is taken before a bare
    /// tile.
    Coffin,
    /// Set up from a statue item.
    Statue,
    /// Set up from a chest item, for what its owner has of their own. See
    /// [`super::belongings`].
    Chest,
    /// Set up from a wardrobe item, for its owner's spare clothes. Saves
    /// keep a piece's place in this list: a new one goes last.
    Wardrobe,
}

/// Tiles the smallest warehouse covers.
pub const WAREHOUSE_TILES: usize = 4;

/// Books one bookcase holds.
pub const BOOKCASE_CAPACITY: u16 = 10;

impl Furniture {
    /// Every tile the piece covers, `at` its middle tile. A bench covers
    /// its [`WorkshopKind::footprint`] and a ballista the 3 by 3 around it.
    pub fn footprint(self, at: Pos) -> Vec<Pos> {
        match self {
            Furniture::Workshop(kind) => kind.footprint(at),
            Furniture::Ballista => (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| at.offset(dx, dy, 0)))
                .collect(),
            _ => vec![at],
        }
    }

    /// Books the piece holds, 0 for pieces that are not shelves.
    pub fn book_capacity(self) -> u16 {
        match self {
            Furniture::Bookcase => BOOKCASE_CAPACITY,
            _ => 0,
        }
    }

    /// A number for each piece, for hashing.
    pub fn code(self) -> u64 {
        match self {
            Furniture::Bed => 0,
            Furniture::Workshop(kind) => 1 + kind as u64,
            Furniture::Chair => 100,
            Furniture::Table => 101,
            Furniture::Well => 102,
            Furniture::CompostBin => 103,
            Furniture::Annex => 104,
            Furniture::Depot => 105,
            Furniture::OfferingPlace => 106,
            Furniture::Bookcase => 107,
            Furniture::WeaponRack => 108,
            Furniture::ArmorStand => 109,
            Furniture::ArcheryTarget => 110,
            Furniture::Ballista => 112,
            Furniture::Catapult => 113,
            Furniture::Axle => 114,
            Furniture::Gear => 115,
            Furniture::WaterWheel => 116,
            Furniture::Windmill => 117,
            Furniture::Treadmill => 118,
            Furniture::Motor => 119,
            Furniture::Pump => 120,
            Furniture::ScrewPump => 121,
            Furniture::Cistern => 122,
            Furniture::Bellows => 125,
            // The way a belt faces is hashed with its load.
            Furniture::Belt(_) => 126,
            Furniture::Chute => 127,
            Furniture::Lift => 140,
            Furniture::Track => 141,
            Furniture::MotorTrack => 142,
            Furniture::TrackStop => 143,
            Furniture::Coffin => 144,
            Furniture::Statue => 145,
            Furniture::Chest => 146,
            Furniture::Wardrobe => 147,
        }
    }

    /// Whether it makes a room finer.
    pub(super) fn adorns(self) -> bool {
        use Furniture::*;
        matches!(self, Chair | Table | Bookcase | Chest | Wardrobe)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum ZoneKind {
    Bedroom,
    Dormitory,
    /// Beds for the hurt only, where doctors treat.
    Hospital,
    /// Grass where tame grazers are led to feed.
    Pasture,
    /// Where people come to pray to their gods. See [`super::faith`].
    Temple,
    /// Where people drink, eat and watch performances. See
    /// [`super::tavern`].
    Tavern,
    /// Cells where convicted citizens serve their days. See
    /// [`super::justice`].
    Jail,
    /// Where a guild of skilled citizens gathers. See [`super::guilds`].
    Guildhall,
    /// Where books are kept and read. See [`super::library`].
    Library,
    /// Piles here cannot be stolen. See [`super::justice`].
    Vault,
    /// Where the dead are buried. See [`World::remains`].
    Tomb,
    /// A room for a post holder who needs an office. See
    /// [`super::posts::Post::needs_office`].
    Office,
    /// Where weapons and armour are kept. See [`super::arms`].
    Armory,
    /// Where squads on Train drill. See [`super::squads`].
    Barracks,
    /// Where squad members with bows practise at targets.
    ArcheryRange,
    /// Four tiles or more with one filter and one priority, one store for
    /// hauling. See [`super::belts`].
    Warehouse,
    /// The seat of the ruler at a capital: a chair in it is the throne.
    ThroneRoom,
    /// Where strangers' bodies go, many to a tile. See [`super::pits`].
    BurialPit,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Zone {
    pub kind: ZoneKind,
    pub area: Area,
    /// The citizen a bedroom belongs to. Dormitories have none.
    pub owner: Option<CitizenId>,
    /// Others who sleep in the bedroom: the owner's spouse, and their
    /// children until grown.
    pub shared: Vec<CitizenId>,
    /// Assigned by hand, so the housing policy leaves it alone.
    pub locked: bool,
    /// The one material a warehouse takes. None takes any.
    pub filter: Option<crate::MaterialId>,
    /// Warehouses with a higher number are filled first.
    pub priority: u8,
    /// The guild a guildhall belongs to, as its labor slot. See
    /// [`super::guilds`].
    pub guild: Option<u8>,
}

impl Zone {
    /// Whether `cid` sleeps here: the owner, or one who shares the room.
    pub fn houses(&self, cid: CitizenId) -> bool {
        self.owner == Some(cid) || self.shared.contains(&cid)
    }
}

pub type ZoneId = Id<Zone>;

/// Sleepiness a citizen loses each tick asleep in a bed. On the ground it
/// is [`super::REST_PER_TICK`].
pub const BED_REST_PER_TICK: u16 = 20;

/// What a room is missing to do its work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneNeed {
    /// No bed stands in it, so nobody can sleep or be treated there, and
    /// housing gives a bedroom to nobody.
    Bed,
    /// Nobody owns it: housing gives a bedroom to a citizen once it has a
    /// bed, and an office goes to a post holder.
    Owner,
    /// No chair stands in it to sit on as a throne.
    Chair,
}

impl ZoneNeed {
    pub fn text(self) -> &'static str {
        match self {
            ZoneNeed::Bed => "Needs a bed inside it",
            ZoneNeed::Owner => "Has no owner yet",
            ZoneNeed::Chair => "Needs a chair inside it",
        }
    }
}

impl World {
    /// Beds standing on the tiles of `area`.
    pub fn beds_in(&self, area: Area) -> usize {
        self.furniture
            .iter()
            .filter(|&(&p, &f)| f == Furniture::Bed && area.contains(p))
            .count()
    }

    /// What zone `id` lacks to work, by the rules the housing, sleep and
    /// needs code use.
    pub fn zone_needs(&self, id: ZoneId) -> Vec<ZoneNeed> {
        let Some(z) = self.zones.get(id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let bed = matches!(
            z.kind,
            ZoneKind::Bedroom | ZoneKind::Dormitory | ZoneKind::Hospital
        );
        if bed && self.beds_in(z.area) == 0 {
            out.push(ZoneNeed::Bed);
        }
        let owned = matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office);
        if owned && z.owner.is_none() {
            out.push(ZoneNeed::Owner);
        }
        let throne = |(&p, &f)| f == Furniture::Chair && z.area.contains(p);
        if z.kind == ZoneKind::ThroneRoom && !self.furniture.iter().any(throne) {
            out.push(ZoneNeed::Chair);
        }
        out
    }

    pub fn furniture(&self) -> &BTreeMap<Pos, Furniture> {
        &self.furniture
    }

    pub fn zones(&self) -> &crate::Store<Zone> {
        &self.zones
    }

    /// Changes whenever furniture, zones or owners change.
    pub fn rooms_version(&self) -> u64 {
        self.rooms_version
    }

    pub fn zone_at(&self, p: Pos) -> Option<(ZoneId, &Zone)> {
        self.zones.iter().find(|(_, z)| z.area.contains(p))
    }

    /// Whether `p` is in any area the player paints: a room zone, stockpile,
    /// farm plot, burrow or the Gather zone.
    pub(super) fn in_any_zone(&self, p: Pos) -> bool {
        self.zone_at(p).is_some()
            || self.stockpile.contains(&p)
            || self.farms.contains_key(&p)
            || self.gather_zone.contains(&p)
            || self.burrows.values().any(|b| b.tiles.contains(&p))
    }

    /// The bedroom a citizen owns, if any.
    pub fn bedroom_of(&self, cid: CitizenId) -> Option<ZoneId> {
        self.zones
            .iter()
            .find(|(_, z)| z.kind == ZoneKind::Bedroom && z.owner == Some(cid))
            .map(|(id, _)| id)
    }

    /// The bedroom a citizen sleeps in, as owner or sharer.
    pub fn sleeps_in(&self, cid: CitizenId) -> Option<ZoneId> {
        self.zones
            .iter()
            .find(|(_, z)| z.kind == ZoneKind::Bedroom && z.houses(cid))
            .map(|(id, _)| id)
    }

    /// Whether `p` is in a vault, where nothing is stolen.
    pub(super) fn in_vault(&self, p: Pos) -> bool {
        self.zone_at(p)
            .is_some_and(|(_, z)| z.kind == ZoneKind::Vault)
    }

    /// The stockpile tiles in vaults.
    pub(super) fn vault_tiles(&self) -> std::collections::BTreeSet<Pos> {
        if !self.zones.iter().any(|(_, z)| z.kind == ZoneKind::Vault) {
            return Default::default();
        }
        let stores = self.stockpile.iter().copied();
        stores.filter(|&p| self.in_vault(p)).collect()
    }

    /// The office a citizen owns, if any.
    pub fn office_of(&self, cid: CitizenId) -> Option<ZoneId> {
        self.zones
            .iter()
            .find(|(_, z)| z.kind == ZoneKind::Office && z.owner == Some(cid))
            .map(|(id, _)| id)
    }

    pub(super) fn in_bed(&self, p: Pos) -> bool {
        self.furniture.get(&p) == Some(&Furniture::Bed)
    }

    /// Puts a piece on every free plain floor tile of the area.
    pub(super) fn place_furniture(&mut self, area: Area, piece: Furniture) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        for at in area.positions() {
            let fits = self
                .map
                .get(at)
                .is_some_and(|t| t.revealed() && t.shape() == Shape::Floor);
            let fits = fits
                && (piece != Furniture::Well || self.well_fits(at))
                && self.magma_fits(at, piece);
            let room = match piece {
                Furniture::Workshop(_) | Furniture::Ballista => self.room_around(at, piece),
                _ => true,
            };
            let taken = self.furniture.contains_key(&at)
                || self.mechs.contains_key(&at)
                || self.sites.contains_key(&at)
                || !self.trees_in_way(at, Piece::Furniture(piece)).is_empty()
                || self.farms.contains_key(&at)
                || self.planned_farms.contains(&at)
                || self.planned_bench_over(at).is_some();
            let fits = fits && room;
            if fits && !taken {
                self.furniture.insert(at, piece);
                self.part_made.remove(&at);
                self.add_workshop(at, piece);
                self.add_bin(at, piece);
                self.add_engine(at, piece);
                self.power_changed(piece);
                self.rooms_version += 1;
            }
        }
    }

    /// Removes furniture from a tile that is no longer plain floor.
    /// A bench goes whole, whichever of its tiles is hit.
    pub(super) fn drop_furniture(&mut self, at: Pos) {
        let at = self.anchor_at(at);
        self.drop_workshop(at);
        self.drop_bin(at);
        self.drop_engine(at);
        self.drop_power(at);
        self.drop_belt(at);
        self.drop_lift_or_cart(at);
        self.part_made.remove(&at);
        if let Some(gone) = self.furniture.remove(&at) {
            self.rooms_version += 1;
            if gone.book_capacity() > 0 {
                self.release_carries(|_, k| k.to == at);
            }
        }
        if let Some(item) = self.placed.remove(&at) {
            self.place_item(item, at);
        }
    }

    /// Replaces every zone the area touches with one zone over the area,
    /// or with nothing for `None`.
    pub(super) fn set_zone(&mut self, area: Area, kind: Option<ZoneKind>) {
        let Some(area) = area.clamped(self.map.size()) else {
            return;
        };
        let hit: Vec<ZoneId> = self
            .zones
            .iter()
            .filter(|(_, z)| overlaps(z.area, area))
            .map(|(id, _)| id)
            .collect();
        if kind == Some(ZoneKind::Warehouse) && area.positions().count() < WAREHOUSE_TILES {
            return;
        }
        for id in hit {
            if let Some(old) = self.zones.remove(id)
                && old.kind == ZoneKind::Warehouse
            {
                self.set_stockpile(old.area, false);
            }
        }
        if let Some(kind) = kind {
            self.zones.insert(Zone {
                kind,
                area,
                owner: None,
                shared: Vec::new(),
                locked: false,
                filter: None,
                priority: 1,
                guild: None,
            });
            if kind == ZoneKind::Warehouse {
                self.set_stockpile(area, true);
            }
            // A pasture needs no clear ground.
            if kind != ZoneKind::Pasture {
                let fruit = self.plants.keys().copied();
                let fruit = fruit.filter(|&p| self.fruit_tree_at(p) == Some(p));
                let trees: Vec<Pos> = self
                    .trees
                    .keys()
                    .copied()
                    .chain(fruit)
                    .filter(|&p| area.contains(p))
                    .collect();
                for p in trees {
                    self.order_mark(p);
                }
            }
        }
        self.rooms_version += 1;
    }

    pub(super) fn disown(&mut self, cid: CitizenId) {
        self.drop_tool(cid);
        for id in [self.bedroom_of(cid), self.office_of(cid)]
            .into_iter()
            .flatten()
        {
            let z = self.zones.get_mut(id).expect("live");
            z.owner = None;
            z.locked = false;
            self.rooms_version += 1;
        }
        self.leave_shares(cid);
        for shop in self.workshops.values_mut() {
            if shop.owner == Some(cid) {
                shop.owner = None;
                self.rooms_version += 1;
            }
        }
    }

    /// Takes `cid` out of every room they share.
    pub(super) fn leave_shares(&mut self, cid: CitizenId) {
        let rooms: Vec<ZoneId> = self
            .zones
            .iter()
            .filter(|(_, z)| z.shared.contains(&cid))
            .map(|(id, _)| id)
            .collect();
        for id in &rooms {
            self.zones
                .get_mut(*id)
                .expect("live")
                .shared
                .retain(|&s| s != cid);
        }
        if !rooms.is_empty() {
            self.rooms_version += 1;
        }
    }

    /// The nearest bed `cid` may sleep in from `start`, with the path to
    /// it in `path`. Their own bedroom comes first, then a free dormitory
    /// bed.
    /// Also whether none was found only because every bed `cid` could
    /// reach is taken for now.
    pub(super) fn find_bed(
        &mut self,
        cid: CitizenId,
        start: Pos,
        path: &mut Vec<Pos>,
    ) -> (Option<Pos>, bool) {
        if self.furniture.is_empty() || self.zones.is_empty() {
            return (None, false);
        }
        let taken: BTreeSet<Pos> = self
            .citizens
            .iter()
            .filter(|&(id, _)| id != cid)
            .filter_map(|(_, c)| c.errand.filter(|e| e.need == Need::Sleep))
            .map(|e| e.at)
            .collect();
        let hurt = self
            .citizens
            .get(cid)
            .is_some_and(super::Citizen::needs_care);
        let mut beds: BTreeMap<Pos, u8> = BTreeMap::new();
        let mut occupied = false;
        for (&p, _) in self.furniture.iter().filter(|(_, f)| **f == Furniture::Bed) {
            let Some((_, zone)) = self.zone_at(p) else {
                continue;
            };
            let rank = match zone.kind {
                ZoneKind::Hospital if hurt => 0,
                ZoneKind::Hospital => continue,
                ZoneKind::Bedroom if zone.houses(cid) => 1,
                ZoneKind::Dormitory => 2,
                ZoneKind::Bedroom
                | ZoneKind::Pasture
                | ZoneKind::Temple
                | ZoneKind::Tavern
                | ZoneKind::Jail
                | ZoneKind::Guildhall
                | ZoneKind::Library
                | ZoneKind::Vault
                | ZoneKind::Tomb
                | ZoneKind::Office
                | ZoneKind::Armory
                | ZoneKind::Barracks
                | ZoneKind::ArcheryRange
                | ZoneKind::Warehouse
                | ZoneKind::ThroneRoom
                | ZoneKind::BurialPit => continue,
            };
            if self.connected(start, p) {
                if taken.contains(&p) {
                    occupied = true;
                } else {
                    beds.insert(p, rank);
                }
            }
        }
        if beds.is_empty() {
            return (None, occupied);
        }
        let found = self.search.best(&self.map, start, path, 0, |p| {
            beds.get(&p).map(|&r| (r, ()))
        });
        (found.map(|(at, _)| at), false)
    }

    /// Furniture on plain floor, zones apart, owners alive and owning one
    /// bedroom and one office each.
    pub(super) fn rooms_consistent(&self) -> Result<(), Pos> {
        if let Some((&at, _)) = self
            .furniture
            .iter()
            .find(|&(&p, _)| self.map.get(p).is_none_or(|t| t.shape() != Shape::Floor))
        {
            return Err(at);
        }
        let zones: Vec<&Zone> = self.zones.iter().map(|(_, z)| z).collect();
        for (i, z) in zones.iter().enumerate() {
            let bad_owner = (z.locked && z.owner.is_none())
                || z.shared.iter().any(|&s| !self.citizens.contains(s))
                || z.owner.is_some_and(|o| {
                    !matches!(z.kind, ZoneKind::Bedroom | ZoneKind::Office)
                        || !self.citizens.contains(o)
                        || zones[..i]
                            .iter()
                            .any(|y| y.owner == Some(o) && y.kind == z.kind)
                });
            if bad_owner || zones[..i].iter().any(|y| overlaps(y.area, z.area)) {
                return Err(z.area.min());
            }
        }
        Ok(())
    }
}

fn overlaps(a: Area, b: Area) -> bool {
    let (a0, a1, b0, b1) = (a.min(), a.max(), b.min(), b.max());
    a0.x <= b1.x && b0.x <= a1.x && a0.y <= b1.y && b0.y <= a1.y && a0.z <= b1.z && b0.z <= a1.z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_piece_has_its_own_hash_code() {
        assert_eq!(Furniture::Bed.code(), 0);
        assert_eq!(Furniture::Chair.code(), 100);
        assert_eq!(Furniture::Table.code(), 101);
        assert_eq!(Furniture::Well.code(), 102);
        assert_eq!(Furniture::CompostBin.code(), 103);
        assert_eq!(Furniture::Annex.code(), 104);
        let kinds = WorkshopKind::ALL;
        for (i, kind) in kinds.into_iter().enumerate() {
            assert_eq!(Furniture::Workshop(kind).code(), 1 + i as u64);
        }
    }
    #[test]
    fn furniture_goes_only_on_free_floor() {
        use crate::world::testkit::{Z, hall};
        use crate::{Area, Piece, Plot, Tree};
        let mut w = hall();
        let at = |x| Pos::new(x, 5, Z);
        w.furniture.insert(at(1), Furniture::Table);
        w.trees.insert(
            at(2),
            Tree {
                growth: 0,
                marked: false,
                feller: None,
            },
        );
        w.farms.insert(at(3), Plot::default());
        w.add_site(at(4), Piece::Furniture(Furniture::Bed));
        w.add_site(
            at(6),
            Piece::Furniture(Furniture::Workshop(WorkshopKind::ALL[0])),
        );
        w.place_furniture(Area::new(at(0), at(5)), Furniture::Chair);
        for x in 1..=4 {
            assert_ne!(w.furniture.get(&at(x)), Some(&Furniture::Chair), "tile {x}");
        }
        assert_eq!(w.furniture.get(&at(0)), Some(&Furniture::Chair));
        assert_eq!(w.furniture.get(&at(5)), None, "under the planned bench");
    }

    #[test]
    fn a_room_lacks_a_bed_and_an_owner_until_it_has_them() {
        use crate::world::testkit::{Z, citizen, hall};
        use crate::{Area, Command};
        let mut w = hall();
        let at = Pos::new(4, 4, Z);
        let room = |w: &mut World, kind| {
            w.submit(Command::SetZone {
                area: Area::single(at),
                zone: Some(kind),
            });
            w.apply_pending();
            w.zone_at(at).unwrap().0
        };
        let id = room(&mut w, ZoneKind::Bedroom);
        assert_eq!(w.zone_needs(id), [ZoneNeed::Bed, ZoneNeed::Owner]);
        w.furniture.insert(at, Furniture::Bed);
        assert_eq!(w.beds_in(Area::single(at)), 1);
        assert_eq!(w.zone_needs(id), [ZoneNeed::Owner]);
        let c = citizen(&mut w, 1, 1);
        w.zones.get_mut(id).unwrap().owner = Some(c);
        assert!(w.zone_needs(id).is_empty());
        w.zones.get_mut(id).unwrap().kind = ZoneKind::Tavern;
        w.furniture.remove(&at);
        assert!(w.zone_needs(id).is_empty());
    }
}
