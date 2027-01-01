//! Raids (see 14). Each season, a settlement whose faction is hostile to
//! the colony and can reach it may send its fighters: named adults from
//! the register who walk the world map as a party. The more the colony
//! is worth the likelier it is, and the band takes a share of the
//! settlement's adults. At the end of the road the party becomes raiders
//! on the map (see `fight.rs`); those who leave it, loaded or beaten,
//! walk home again as a party, fewer than set out, carrying what they took.

use std::collections::BTreeSet;

use super::World;
use super::arms::loadout_for_wealth;
use super::director::Spend;
use super::siege::{Siege, is_siege_size};
use super::wealth::{item_value, unit_value};
use crate::{
    ARMY_MAX, Allegiance, Army, ArmyGoal, ArmyPlan, DAY_TICKS, Event, Happened, Home, Id, ItemKind,
    MaterialId, Party, PartyId, PersonId, Pos, Purpose, Quality, Rng, SettlementId, YEAR_TICKS,
};

const RAID_SALT: u64 = 0x1f83_d9ab_fb41_bd6b;
/// A faction standing this badly or worse with the colony may raid it.
pub const RAID_STANDING: i8 = -20;
/// Seasonal odds that a hostile settlement raids a colony worth nothing
/// and barely hostile; wealth, deeper hostility and nearness raise it.
pub const RAID_CHANCE: f32 = 0.2;
/// Wealth that adds one more share to the odds, up to four.
pub const RAID_WEALTH: u64 = 3000;
/// A settlement needs this many adults of fighting age to raid at all.
pub const RAID_MIN_ADULTS: usize = 4;
/// A band is one adult in this many, at least two and at most
/// [`RAID_MAX`].
pub const RAID_SHARE: usize = 4;
pub const RAID_MAX: usize = 12;
/// Days out at which the colony sees a raid coming.
pub const RAID_WARNING_DAYS: u32 = 2;
/// Ticks on the map before a band gives up and leaves.
pub const RAID_STAY: u64 = 4 * DAY_TICKS;
/// Further ticks a raider who cannot reach an edge has, before they slip
/// away unseen.
pub const RAID_GRACE: u64 = DAY_TICKS;
/// Units of goods one raider carries off.
pub const RAID_LOAD: u16 = 20;
/// A material worth this much a unit is worth a raid: cloth, metal, gems
/// and coins are, wood, stone, hay, seeds and plain food are not. An item
/// must be worth this much times the units in one.
const RAID_WORTH: u64 = 4;
/// What an artifact, a book or a magic thing draws a raider as, at least.
const TREASURE_LURE: u64 = 500;
/// Steps added to every walk when loads are weighed against it, so a
/// short walk does not beat a far richer load.
pub(super) const WALK_BASE: u64 = 40;

/// What a load of the goods is worth to a raider, when worth a raid.
pub(super) fn raid_goods(material: MaterialId, amount: u16) -> Option<u64> {
    let unit = unit_value(material);
    (unit >= RAID_WORTH).then(|| unit * u64::from(amount.min(RAID_LOAD)))
}

/// How long a faction remembers a tile that hurt its raiders.
pub const LORE_SPAN: u64 = 3 * YEAR_TICKS;
/// What each remembered tile adds to a raider's walk, in steps. Large
/// enough to go a long way round, small enough to cross when there is no
/// other way.
pub const LORE_DREAD: u32 = 500;
/// How long a settlement waits after its band gets home (or all fall)
/// before it may raid again, so each raids at most once a year.
pub const RAID_REST: u64 = YEAR_TICKS;
/// Standing a faction loses with the colony each time its band comes
/// onto the map, so raids feed a feud.
pub const RAID_ANGER: i8 = 3;
/// Times likelier a raid is from a realm the colony declared Hostile.
const DECLARED_RAID_BOOST: f32 = 1.5;

pub type RaiderId = Id<Raider>;

/// What a raider carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Loot {
    Goods {
        material: MaterialId,
        amount: u16,
    },
    Piece {
        kind: ItemKind,
        material: MaterialId,
        quality: Quality,
    },
    /// The First Star itself, which no other piece may stand in for.
    FirstStar,
}

/// Colony wealth from which some raiders carry bows.
const ARCHER_WEALTH: u64 = 2000;

/// A stable hash of a raider's id.
fn lot(id: RaiderId) -> u64 {
    (u64::from(id.index()) ^ u64::from(id.generation()).rotate_left(7))
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// One raider in four is an archer.
fn is_archer(id: RaiderId) -> bool {
    lot(id) >> 62 == 0
}

/// One in four of those who would carry a sword has a hammer.
fn is_hammerer(id: RaiderId) -> bool {
    (lot(id) >> 60) & 3 == 0
}

impl Raider {
    /// Health out of [`super::HEALTH`], for the colour of a sprite and the like.
    pub fn health(&self) -> u8 {
        super::HEALTH.saturating_sub(self.body.harm())
    }

    /// Gives a raider that much health left, as a test sets the scene.
    #[cfg(test)]
    pub(crate) fn set_health(&mut self, health: u8) {
        self.body = super::Body::of_harm(super::HEALTH.saturating_sub(health));
    }

    /// Too hurt to fight: they run for the edge.
    pub fn down(&self) -> bool {
        self.body.harm() >= super::blows::DOWN_AT
    }
}

impl World {
    /// What an item is worth to a raider, when worth a raid.
    pub(super) fn raid_item(&self, id: crate::ItemId) -> Option<u64> {
        let item = self.items.get(id)?;
        let worth = self.item_worth(id);
        if item.artifact.is_some() || item.book.is_some() || item.magic.is_some() {
            return Some(worth.max(TREASURE_LURE));
        }
        (worth >= item_value(crate::material::WOOD, Quality::Plain) * RAID_WORTH).then_some(worth)
    }
}

impl Loot {
    /// What it is worth, at the values wealth uses.
    pub fn value(self) -> u64 {
        match self {
            Loot::Goods { material, amount } => u64::from(amount) * unit_value(material),
            Loot::Piece {
                material, quality, ..
            } => item_value(material, quality),
            Loot::FirstStar => item_value(crate::material::METAL, Quality::Masterwork),
        }
    }
}

/// A person of a raid party, on the map.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Raider {
    pub pos: Pos,
    pub person: PersonId,
    /// The party they came with.
    pub band: PartyId,
    /// Hurts, on the same parts and wounds a citizen has.
    pub body: super::Body,
    /// What they wield and wear; they drop it when they fall.
    pub gear: Vec<super::Gear>,
    /// Arrows left for a bow.
    pub ammo: u8,
    /// Remaining steps in reverse order: the next step is the last element.
    pub path: Vec<Pos>,
    pub move_cooldown: u32,
    pub loot: Option<Loot>,
    /// Heading for the edge to go home.
    pub leaving: bool,
}

/// A raid party that has walked onto the map.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Band {
    pub party: PartyId,
    pub from: SettlementId,
    /// The road they came by, from home to the colony's region.
    pub route: Vec<(u32, u32)>,
    pub size: u16,
    /// What they are after and how it is going; its age is the ticks
    /// since they arrived.
    pub army: Army,
    /// Those who walked off the map, to go home.
    pub gone: Vec<PersonId>,
    /// Value of what those carried off.
    pub loot: u64,
    /// Too many fell: everyone runs.
    pub routed: bool,
    /// Tiles where a trap or piston hurt or killed one of them; the
    /// faction learns them if any of the band gets away.
    pub hazards: Vec<Pos>,
    /// How a siege army means to get in; none for an ordinary raid.
    pub siege: Option<Siege>,
    /// Fighters of a siege army waiting off the map, to come on as the
    /// first wave thins.
    pub reserve: Vec<PersonId>,
    /// Set when the band is thieves, snatchers or an ambush, not a raid.
    pub sneak: Option<super::threats::Sneak>,
}

impl World {
    pub fn raiders(&self) -> &crate::Store<Raider> {
        &self.raiders
    }

    pub fn bands(&self) -> &[Band] {
        &self.bands
    }

    /// Value of the loot a settlement's raiders have carried home.
    pub fn plunder(&self, from: SettlementId) -> u64 {
        self.plunder.get(&from).copied().unwrap_or(0)
    }

    /// A raid is on the map, or walking the last few days to it. Step 7's
    /// warrens plug in through [`World::raid_sources`].
    pub fn under_raid(&self) -> bool {
        self.raid
            || self.bands.iter().any(|b| !b.hidden())
            || self.world_map.parties.iter().any(|p| {
                p.purpose == Purpose::Raid
                    && !p.homeward
                    && p.days_to_go(&self.world_map) <= RAID_WARNING_DAYS
            })
    }

    /// Sends a raid band from `from` at once, for the soak. False when the
    /// town cannot field one or a raid is already out.
    pub fn send_raid_for_tests(&mut self, from: SettlementId) -> bool {
        if self.raid_out() {
            return false;
        }
        let adults = self.people.adults_at(Home::Town(from));
        if adults.len() < RAID_MIN_ADULTS {
            return false;
        }
        let size = (adults.len() / RAID_SHARE).clamp(2, RAID_MAX);
        self.send_band(from, adults, size)
    }

    /// Puts a raider of `band` on the map at `at`, for tests of what lists them.
    pub fn put_raider_for_tests(&mut self, person: PersonId, band: PartyId, at: Pos) {
        self.put_raider(person, band, at);
    }

    /// Stands in for a raid in tests.
    pub fn set_raid_for_tests(&mut self, on: bool) {
        self.raid = on;
    }

    /// Settlements that may raid the colony: their faction stands badly
    /// with it, they can reach it, and word of it has reached them.
    pub fn raid_sources(&self) -> Vec<SettlementId> {
        let map = &self.world_map;
        (0..map.settlements.len() as SettlementId)
            .filter(|&t| {
                let faction = map.settlements[usize::from(t)].faction;
                (map.standing[usize::from(faction)] <= RAID_STANDING
                    || self.ring_wanted_by(faction))
                    && map.days_away[usize::from(t)].is_some()
                    && map.knows_of_colony(t)
            })
            .collect()
    }

    /// A raid party is walking toward the colony or fighting in it.
    pub(super) fn raid_out(&self) -> bool {
        !self.bands.is_empty()
            || self
                .world_map
                .parties
                .iter()
                .any(|p| matches!(p.purpose, Purpose::Raid | Purpose::Sneak(_)) && !p.homeward)
    }

    /// Seasonal odds that a settlement raids: richer colonies, deeper
    /// hostility and nearer settlements raise them.
    pub(super) fn raid_odds(&self, from: SettlementId, wealth: u64) -> f32 {
        let map = &self.world_map;
        let faction = map.settlements[usize::from(from)].faction;
        let anger = f32::from(-map.standing[usize::from(faction)]) / f32::from(-RAID_STANDING);
        let rich = 1.0 + (wealth as f32 / RAID_WEALTH as f32).min(4.0);
        let days = map.days_away[usize::from(from)].unwrap_or(0) as f32;
        let declared = if map.declared(faction) || map.war_with(faction).is_some() {
            DECLARED_RAID_BOOST
        } else {
            1.0
        };
        (RAID_CHANCE * rich * anger.clamp(1.0, 3.0) * declared / (1.0 + days / 30.0)).min(1.0)
    }

    /// Once a season one hostile settlement may send a band, and only
    /// one raid is out at a time. A strong realm the colony has declared
    /// hostile sends a siege army instead.
    pub(super) fn send_raid(&mut self) {
        self.forget_old_lore();
        if self.in_grace_year() || self.lost || self.citizens.is_empty() || self.raid_out() {
            return;
        }
        let wealth = self.wealth();
        let mut rng = Rng::mixed(self.tick ^ RAID_SALT);
        for from in self.raid_sources() {
            let adults = self.people.adults_at(Home::Town(from));
            if self.raid_rest.get(&from).is_some_and(|&t| t > self.tick)
                || adults.len() < RAID_MIN_ADULTS
                || !rng.chance(self.raid_odds(from, wealth))
            {
                continue;
            }
            let faction = self.world_map.settlements[usize::from(from)].faction;
            let siege = (self.world_map.declared(faction) || self.at_war_with(faction))
                .then(|| self.siege_size(adults.len()))
                .flatten();
            let size = siege.unwrap_or((adults.len() / RAID_SHARE).clamp(2, RAID_MAX));
            let spend = if siege.is_some() {
                Spend::Siege(size)
            } else {
                Spend::Raid(size)
            };
            if !self.director_allows(spend, Some(from)) {
                return;
            }
            if self.send_band(from, adults, size) {
                self.director_spend(spend, Some(from));
                return;
            }
        }
    }

    /// Sends `size` of `adults` of `from` against the colony.
    pub(super) fn send_band(
        &mut self,
        from: SettlementId,
        mut adults: Vec<PersonId>,
        size: usize,
    ) -> bool {
        let town = &self.world_map.settlements[usize::from(from)];
        let Some(route) = self.world_map.route((town.x, town.y), self.world_map.site) else {
            return false;
        };
        if route.len() < 2 {
            return false;
        }
        let mut rng = Rng::mixed(self.tick ^ RAID_SALT ^ u64::from(from));
        let mut band = Vec::with_capacity(size);
        for p in self.old_orcs_at(from) {
            if band.len() < size {
                adults.retain(|&a| a != p);
                band.push(p);
            }
        }
        while band.len() < size {
            band.push(adults.swap_remove(rng.range_i32(0, adults.len() as i32) as usize));
        }
        self.set_out(Purpose::Raid, band, from, route);
        let party = self.world_map.parties.last().expect("just set out");
        if party.days_to_go(&self.world_map) <= RAID_WARNING_DAYS {
            let party = party.clone();
            self.note_raid(&party);
        }
        true
    }

    /// Old orcs living at `from`, fit or not for work: they ride with any
    /// band the town sends, to seek a death in battle.
    pub(super) fn old_orcs_at(&self, from: SettlementId) -> Vec<PersonId> {
        let year = self.people.year;
        let faction = self.world_map.settlements[usize::from(from)].faction;
        // Only a realm the colony stands badly with, or is at war with,
        // sends its old orcs against it.
        let hostile = self.world_map.standing[usize::from(faction)] <= RAID_STANDING
            || self.at_war_with(faction)
            || self.ring_wanted_by(faction);
        if !hostile {
            return Vec::new();
        }
        let ruler = self.world_map.factions[usize::from(faction)].ruler;
        self.people
            .living()
            .into_iter()
            .filter(|&p| {
                let who = self.people.get(p);
                who.home == Home::Town(from) && who.seeks_death(year) && Some(p) != ruler
            })
            .collect()
    }

    /// Tells the colony of a raid that has just come within sight.
    pub(super) fn note_raid(&mut self, party: &Party) {
        self.chronicle(Happened::RaidSeen {
            from: party.from,
            count: party.members.len() as u16,
        });
        self.events.push(Event::RaidSeen {
            party: party.id,
            from: party.from,
            count: party.members.len() as u16,
            days: party.days_to_go(&self.world_map),
        });
    }

    /// A raid party at the end of its road walks onto the map at the edge
    /// facing home, or home again if there is nothing to raid.
    pub(super) fn raid_arrives(&mut self, mut party: Party) {
        if party.homeward {
            self.settle_raid(&party);
            return;
        }
        if !self.lost
            && !self.citizens.is_empty()
            && let Some(at) = self.entry(party.last_step())
        {
            self.begin_raid(party, at);
            return;
        }
        party.turn_back(&self.world_map);
        self.events.push(Event::PartyTurnedBack { party: party.id });
        self.world_map.parties.push(party);
    }

    pub(super) fn put_raider(&mut self, person: PersonId, band: PartyId, at: Pos) {
        let wealth = self.wealth();
        // An old orc seeking his death comes very armed: the best kit a
        // band of his realm fields, whatever the colony is worth.
        let seeker = (person as usize) < self.people.len()
            && self.people.get(person).seeks_death(self.people.year);
        let id = self.raiders.insert(Raider {
            pos: at,
            person,
            band,
            body: super::Body::default(),
            gear: loadout_for_wealth(if seeker { u64::MAX } else { wealth }),
            ammo: 0,
            path: Vec::new(),
            move_cooldown: 0,
            loot: None,
            leaving: false,
        });
        if wealth >= ARCHER_WEALTH && !seeker && is_archer(id) {
            let r = self.raiders.get_mut(id).expect("just inserted");
            r.gear.retain(|g| g.slot() != Some(super::Slot::Hand));
            r.gear.push(super::Gear {
                kind: ItemKind::Bow,
                material: crate::material::WOOD,
            });
            r.ammo = super::blows::QUIVER;
        } else if !seeker && is_hammerer(id) {
            let r = self.raiders.get_mut(id).expect("just inserted");
            for g in r.gear.iter_mut().filter(|g| g.kind == ItemKind::Sword) {
                g.kind = ItemKind::Hammer;
            }
        }
    }

    fn begin_raid(&mut self, party: Party, at: Pos) {
        let besieges = is_siege_size(party.members.len());
        let on_map = if besieges {
            party.members.len().min(usize::from(ARMY_MAX))
        } else {
            party.members.len()
        };
        for &person in &party.members[..on_map] {
            self.put_raider(person, party.id, at);
        }
        let size = on_map as u16;
        let reserve = party.members[on_map..].to_vec();
        let mut army = Army::new(ArmyGoal::Loot, usize::from(size));
        army.set_plan(if besieges {
            ArmyPlan::Siege
        } else {
            ArmyPlan::Assault
        });
        let siege = besieges.then(|| self.begin_siege(at));
        self.bands.push(Band {
            party: party.id,
            from: party.from,
            route: party.route,
            size,
            army,
            gone: Vec::new(),
            loot: 0,
            routed: false,
            hazards: Vec::new(),
            siege,
            reserve,
            sneak: None,
        });
        self.anger_faction(party.from);
        self.saw_raid(party.from, size, besieges);
        self.chronicle(Happened::RaidArrived {
            from: party.from,
            count: size,
        });
        self.events.push(Event::RaidArrived {
            from: party.from,
            at,
            count: size,
        });
    }

    /// Bands with nobody left on the map are done: the ones who walked
    /// off set out for home, and the settlement rests.
    pub(super) fn finish_bands(&mut self) {
        let mut i = 0;
        while i < self.bands.len() {
            let id = self.bands[i].party;
            if self.raiders.iter().any(|(_, r)| r.band == id) || !self.bands[i].reserve.is_empty() {
                i += 1;
            } else {
                let band = self.bands.remove(i);
                self.band_leaves(band);
            }
        }
    }

    pub(super) fn band_leaves(&mut self, mut band: Band) {
        let reserve = std::mem::take(&mut band.reserve);
        band.gone.extend(reserve);
        let survivors = band.gone.len() as u16;
        band.army.set_plan(ArmyPlan::Home);
        self.war_battle(band.from, band.size, survivors, band.loot);
        if usize::from(survivors) < usize::from(band.size) {
            self.add_to_legend(crate::Feat::Raid);
        }
        if band.sneak.is_none() {
            self.saw_raid_end(band.from, survivors, band.loot > 0);
            self.chronicle(Happened::RaidLeft {
                from: band.from,
                survivors,
                loot: band.loot.min(u64::from(u32::MAX)) as u32,
            });
            self.events.push(Event::RaidLeft {
                from: band.from,
                survivors,
                loot: band.loot.min(u64::from(u32::MAX)) as u32,
            });
        }
        // Covers a band that all fell, and the walk home; settle_raid
        // starts the rest again when the survivors get there.
        self.raid_rest.insert(band.from, self.tick + RAID_REST);
        if survivors == 0 {
            return;
        }
        self.learn_hazards(band.from, &band.hazards);
        let mut route = band.route;
        route.reverse();
        let mut party = Party::new(
            band.party,
            band.sneak
                .map_or(Purpose::Raid, |s| Purpose::Sneak(s.threat)),
            band.gone,
            band.from,
            route,
            &self.world_map,
        );
        party.homeward = true;
        self.road_loot.insert(party.id, band.loot);
        self.world_map.parties.push(party);
    }

    /// A raid on the colony sours its faction a little more. Warrens sit
    /// at a fixed standing already.
    fn anger_faction(&mut self, from: SettlementId) {
        let faction = self.world_map.settlements[usize::from(from)].faction;
        if self.world_map.factions[usize::from(faction)].is_warren() {
            return;
        }
        let s = &mut self.world_map.standing[usize::from(faction)];
        *s = s.saturating_sub(RAID_ANGER).max(-100);
    }

    /// The faction of `from` now knows these tiles hurt raiders.
    fn learn_hazards(&mut self, from: SettlementId, tiles: &[Pos]) {
        let faction = self.world_map.settlements[usize::from(from)].faction;
        for &p in tiles {
            self.trap_lore.insert((faction, p), self.tick);
        }
    }

    /// Notes that the band of `raider` was hurt on these tiles.
    pub(super) fn band_hurt_at(&mut self, band: PartyId, tiles: &[Pos]) {
        if let Some(b) = self.bands.iter_mut().find(|b| b.party == band) {
            for &p in tiles {
                if !b.hazards.contains(&p) {
                    b.hazards.push(p);
                }
            }
        }
    }

    /// Tiles the faction of a band still remembers as deadly.
    pub(super) fn dreaded_by(&self, band: PartyId) -> BTreeSet<Pos> {
        let Some(from) = self.bands.iter().find(|b| b.party == band).map(|b| b.from) else {
            return BTreeSet::new();
        };
        let faction = self.world_map.settlements[usize::from(from)].faction;
        self.trap_lore
            .iter()
            .filter(|&(&(f, _), &t)| f == faction && self.tick < t + LORE_SPAN)
            .map(|(&(_, p), _)| p)
            .collect()
    }

    /// How many tiles the faction remembers as deadly.
    pub fn traps_known_to(&self, faction: crate::FactionId) -> usize {
        self.trap_lore
            .iter()
            .filter(|&(&(f, _), &t)| f == faction && self.tick < t + LORE_SPAN)
            .count()
    }

    /// Lets a faction know a tile, as after a raid that got away.
    pub fn teach_trap_for_tests(&mut self, faction: crate::FactionId, at: Pos) {
        self.trap_lore.insert((faction, at), self.tick);
    }

    /// Lets go of what has been forgotten.
    fn forget_old_lore(&mut self) {
        let tick = self.tick;
        self.trap_lore.retain(|_, &mut t| tick < t + LORE_SPAN);
    }

    /// Survivors reach home with their loot.
    pub(super) fn settle_raid(&mut self, party: &Party) {
        let faction = self.world_map.settlements[usize::from(party.from)].faction;
        for &p in &party.members {
            self.people
                .resettle(p, Home::Town(party.from), Allegiance::Faction(faction));
        }
        let loot = self.road_loot.remove(&party.id).unwrap_or(0);
        *self.plunder.entry(party.from).or_default() += loot;
        self.raid_rest.insert(party.from, self.tick + RAID_REST);
        self.events.push(Event::RaidHome {
            party: party.id,
            from: party.from,
            survivors: party.members.len() as u16,
            loot: loot.min(u64::from(u32::MAX)) as u32,
        });
    }

    /// People of the register who are raiding: on the map or walking
    /// off it, so the lineage pass leaves them be.
    pub(super) fn raiding_people(&self) -> impl Iterator<Item = PersonId> + '_ {
        self.raiders.iter().map(|(_, r)| r.person).chain(
            self.bands
                .iter()
                .flat_map(|b| b.gone.iter().chain(&b.reserve).copied()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fight::tests::{M, Z, scene};
    use crate::world::mechanism::{Mech, TRAP_RESET};
    use crate::world::testkit;
    use crate::{Area, Command, MechKind, Shape, Tile, YEAR_TICKS, material};

    const FACTION: crate::FactionId = 0;

    fn trap_at() -> Pos {
        Pos::new(M + 2, M, Z)
    }

    fn pile_at() -> Pos {
        Pos::new(M + 4, M, Z)
    }

    /// A raider at the west end of a lane with a pile at the east end and
    /// a trap between. The lane's sides are walls and its west end is
    /// open. With `east_open` the lane can be got round by the east end.
    fn lane(east_open: bool) -> World {
        let mut w = scene(0, 1);
        let wall = Tile::new(material::STONE, Shape::Wall);
        for x in M..=M + 5 {
            for dy in [-1, 1] {
                w.map.set(Pos::new(x, M + dy, Z), wall);
            }
        }
        if !east_open {
            w.map.set(Pos::new(M + 5, M, Z), wall);
        }
        w.reach.rebuild(&w.map);
        w.submit(Command::PlaceMechanism {
            area: Area::single(trap_at()),
            kind: MechKind::Trap,
        });
        w.submit(Command::AddGoods {
            at: pile_at(),
            material: material::FOOD,
            amount: 100,
        });
        w.step();
        assert!(w.mechs.contains_key(&trap_at()), "the trap fits");
        w
    }

    fn faction_of_band(w: &World) -> crate::FactionId {
        let from = w.bands[0].from;
        w.world_map.settlements[usize::from(from)].faction
    }

    /// The path the one raider picks toward the pile.
    fn picked_path(w: &mut World) -> Vec<Pos> {
        let id = w.raiders.id_at(0).unwrap();
        w.raiders.get_mut(id).unwrap().path.clear();
        w.pick_target(id);
        w.raiders.get(id).unwrap().path.clone()
    }

    /// A raider with a pile on a ledge one level up, reached by a flight
    /// of two stairs whose tiles are what the builders leave.
    fn ledge_by_stair() -> World {
        let mut w = scene(0, 1);
        let stair = Tile::new(material::BLOCK, Shape::Stair);
        let at = Pos::new(M + 2, M, Z);
        w.map.set(at, stair);
        w.map.set(at.up(), stair);
        for x in [M + 3, M + 4] {
            w.map.set(
                Pos::new(x, M, Z + 1),
                Tile::new(material::BLOCK, Shape::Floor),
            );
        }
        w.reach.rebuild(&w.map);
        w.submit(Command::AddGoods {
            at: pile_at().up(),
            material: material::FOOD,
            amount: 100,
        });
        w.step();
        w
    }

    #[test]
    fn a_raider_climbs_a_built_stair_like_a_dug_one() {
        for built in [material::BLOCK, material::STONE] {
            let mut w = ledge_by_stair();
            let at = Pos::new(M + 2, M, Z);
            for p in [at, at.up()] {
                w.map.set(p, Tile::new(built, Shape::Stair));
            }
            w.reach.rebuild(&w.map);
            let path = picked_path(&mut w);
            assert_eq!(path.first(), Some(&pile_at().up()), "{built:?}");
            assert!(path.contains(&at.up()));
        }
    }

    #[test]
    fn ordinary_raiders_never_build() {
        let mut w = ledge_by_stair();
        let site = Pos::new(M + 3, M + 2, Z);
        w.submit(Command::AddGoods {
            at: Pos::new(M + 1, M + 2, Z),
            material: material::BLOCK,
            amount: 4,
        });
        w.submit(Command::PlanStairwell {
            area: Area::single(site),
        });
        for _ in 0..600 {
            w.step();
        }
        let planned = w.sites().get(&site).expect("still waiting");
        assert_eq!((planned.progress, planned.brought()), (0, 0));
        assert_eq!(w.map.get(site).unwrap().shape(), Shape::Floor);
    }

    #[test]
    fn a_raider_walks_over_a_trap_nobody_has_seen_fire() {
        let mut w = lane(false);
        let f = faction_of_band(&w);
        assert!(picked_path(&mut w).contains(&trap_at()));
        let mut sprung = false;
        for _ in 0..400 {
            w.step();
            sprung = w.events.contains(&Event::TrapSprung { at: trap_at() });
            if sprung {
                break;
            }
        }
        assert!(sprung);
        assert_eq!(w.traps_known_to(f), 0, "not yet learned");
    }

    #[test]
    fn a_raider_finds_no_path_through_a_grate() {
        let mut w = lane(false);
        assert!(!picked_path(&mut w).is_empty(), "the lane is open first");
        let grate = Pos::new(M + 3, M, Z);
        w.submit(Command::PlaceMechanism {
            area: Area::single(grate),
            kind: MechKind::Grate,
        });
        w.apply_pending();
        assert!(w.mechs.contains_key(&grate), "the grate fits");
        assert!(picked_path(&mut w).is_empty(), "the grate bars the lane");
    }

    #[test]
    fn a_faction_that_knows_a_trap_goes_round_it() {
        let mut w = lane(true);
        let f = faction_of_band(&w);
        let direct = picked_path(&mut w);
        assert!(direct.contains(&trap_at()), "before it learns, straight on");
        w.teach_trap_for_tests(f, trap_at());
        let round = picked_path(&mut w);
        assert!(!round.is_empty());
        assert!(!round.contains(&trap_at()), "{round:?}");
        assert_eq!(*round.first().unwrap(), pile_at());
        let mut other = lane(true);
        let stranger = f + 1;
        other.teach_trap_for_tests(stranger, trap_at());
        assert!(picked_path(&mut other).contains(&trap_at()), "per faction");
    }

    #[test]
    fn with_no_other_way_a_faction_still_crosses_a_known_trap() {
        let mut w = lane(false);
        let f = faction_of_band(&w);
        w.teach_trap_for_tests(f, trap_at());
        let path = picked_path(&mut w);
        assert_eq!(*path.first().unwrap(), pile_at());
        assert!(path.contains(&trap_at()));
    }

    #[test]
    fn a_remembered_trap_is_forgotten_after_the_span() {
        let mut w = lane(true);
        let f = faction_of_band(&w);
        w.teach_trap_for_tests(f, trap_at());
        w.tick += LORE_SPAN - 1;
        assert_eq!(w.traps_known_to(f), 1);
        assert!(!w.dreaded_by(77).is_empty());
        w.tick += 1;
        assert_eq!(w.traps_known_to(f), 0);
        assert!(w.dreaded_by(77).is_empty());
        assert!(picked_path(&mut w).contains(&trap_at()));
        w.forget_old_lore();
        assert!(w.trap_lore.is_empty());
    }

    #[test]
    fn a_band_that_gets_away_after_a_trap_teaches_its_faction() {
        let mut w = lane(false);
        let f = faction_of_band(&w);
        let mut left = false;
        for _ in 0..9000 {
            w.step();
            left |= w.events.iter().any(|e| matches!(e, Event::RaidLeft { .. }));
            if left {
                break;
            }
        }
        assert!(left, "the hurt raider walked off");
        assert_eq!(w.traps_known_to(f), 1);
        assert!(w.trap_lore.contains_key(&(f, trap_at())));
    }

    #[test]
    fn a_band_that_all_died_teaches_nothing() {
        let mut w = lane(false);
        let f = faction_of_band(&w);
        let id = w.raiders.id_at(0).unwrap();
        w.raiders.get_mut(id).unwrap().pos = trap_at();
        w.raiders.get_mut(id).unwrap().set_health(1);
        w.step();
        w.step();
        assert!(w.raiders.is_empty(), "the trap killed it");
        assert!(w.bands.is_empty(), "the band is done");
        assert_eq!(w.traps_known_to(f), 0);
    }

    #[test]
    fn a_trap_that_has_not_reset_hurts_nobody_and_teaches_nothing() {
        let mut w = lane(false);
        let id = w.raiders.id_at(0).unwrap();
        w.raiders.get_mut(id).unwrap().pos = trap_at();
        let Some(Mech::Trap(t)) = w.mechs.get_mut(&trap_at()) else {
            panic!("a trap");
        };
        t.ready_at = w.tick + TRAP_RESET;
        w.fire_trap(trap_at());
        assert!(w.bands[0].hazards.is_empty());
    }

    #[test]
    fn each_raid_that_arrives_lowers_the_factions_standing() {
        let mut w = scene(2, 0);
        let from = (1..w.world_map.settlements.len())
            .find(|&t| w.people.adults_at(Home::Town(t as SettlementId)).len() >= 2)
            .expect("a town with two adults");
        let f = w.world_map.settlements[from].faction;
        w.world_map.standing[usize::from(f)] = -30;
        let town = &w.world_map.settlements[from];
        let route = w
            .world_map
            .route((town.x, town.y), w.world_map.site)
            .unwrap();
        let members = w.people.adults_at(Home::Town(from as SettlementId))[..2].to_vec();
        let party = Party::new(
            5,
            Purpose::Raid,
            members,
            from as SettlementId,
            route,
            &w.world_map,
        );
        w.raid_arrives(party);
        assert_eq!(w.bands.len(), 2, "the band came onto the map");
        assert_eq!(w.world_map.standing[usize::from(f)], -30 - RAID_ANGER);
    }

    #[test]
    fn raids_never_push_standing_below_the_floor() {
        let mut w = scene(2, 0);
        let f = w.world_map.settlements[1].faction;
        w.world_map.standing[usize::from(f)] = -99;
        w.anger_faction(1);
        assert_eq!(w.world_map.standing[usize::from(f)], -100);
        w.anger_faction(1);
        assert_eq!(w.world_map.standing[usize::from(f)], -100);
    }

    #[test]
    fn a_warrens_standing_is_left_alone() {
        let mut w = scene(2, 0);
        let warren = (0..w.world_map.settlements.len()).find(|&t| {
            let f = w.world_map.settlements[t].faction;
            w.world_map.factions[usize::from(f)].is_warren()
        });
        let Some(t) = warren else { return };
        let f = w.world_map.settlements[t].faction;
        let before = w.world_map.standing[usize::from(f)];
        w.anger_faction(t as SettlementId);
        assert_eq!(w.world_map.standing[usize::from(f)], before);
    }

    #[test]
    fn what_a_faction_knows_is_part_of_the_world_state() {
        let mut a = lane(false);
        let b = lane(false);
        assert_eq!(a.state_hash(), b.state_hash());
        a.teach_trap_for_tests(FACTION, trap_at());
        assert_ne!(a.state_hash(), b.state_hash());
        let mut c = lane(false);
        c.band_hurt_at(77, &[trap_at()]);
        assert_ne!(c.state_hash(), b.state_hash());
    }

    /// Whether a raid is out after `send_raid` on any of the ticks, which
    /// each seed the odds differently.
    fn raid_sent_on(w: &mut World, ticks: impl Iterator<Item = u64>) -> Option<u64> {
        for tick in ticks {
            w.tick = tick;
            w.send_raid();
            if w.raid_out() {
                return Some(tick);
            }
        }
        None
    }

    fn raiding_world() -> World {
        let mut w = testkit::hostile_colony(RAID_STANDING - 30, 8);
        w.set_threat_budget_for_tests(10_000);
        w
    }

    #[test]
    fn a_raid_is_sent_only_after_the_first_year_to_a_colony_that_stands_with_none_out() {
        let after = YEAR_TICKS..YEAR_TICKS + 4000;
        let tick = raid_sent_on(&mut raiding_world(), after.clone()).expect("a raid comes");
        let mut w = raiding_world();
        assert!(raid_sent_on(&mut w, 0..4000).is_none(), "grace year");
        let mut w = raiding_world();
        w.lost = true;
        assert!(raid_sent_on(&mut w, tick..tick + 1).is_none(), "lost");
        let mut w = raiding_world();
        let folk: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
        for id in folk {
            w.citizens.remove(id);
        }
        assert!(
            raid_sent_on(&mut w, tick..tick + 1).is_none(),
            "no one left"
        );
        let mut w = raiding_world();
        let from = w.raid_sources()[0];
        assert!(w.send_raid_for_tests(from));
        let parties = w.world_map.parties.len();
        let bands = w.bands.len();
        for t in after {
            w.tick = t;
            w.send_raid();
        }
        assert_eq!(w.world_map.parties.len(), parties, "one raid at a time");
        assert_eq!(w.bands.len(), bands);
    }
}
