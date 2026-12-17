//! Raids (see 14). Each season, a settlement whose faction is hostile to
//! the colony and can reach it may send its fighters: named adults from
//! the register who walk the world map as a party. The more the colony
//! is worth the likelier it is, and the band takes a share of the
//! settlement's adults. At the end of the road the party becomes raiders
//! on the map (see `fight.rs`); those who leave it, loaded or beaten,
//! walk home again as a party, fewer than set out, carrying what they took.

use super::World;
use super::wealth::{item_value, unit_value};
use crate::{
    Allegiance, DAY_TICKS, Event, Happened, Home, Id, ItemKind, MaterialId, Party, PartyId,
    PersonId, Pos, Purpose, Quality, Rng, SEASON_TICKS, SettlementId, YEAR_TICKS,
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
}

impl Loot {
    /// What it is worth, at the values wealth uses.
    pub fn value(self) -> u64 {
        match self {
            Loot::Goods { material, amount } => u64::from(amount) * unit_value(material),
            Loot::Piece {
                material, quality, ..
            } => item_value(material, quality),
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
    pub health: u8,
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
    /// Ticks since they arrived.
    pub age: u64,
    /// Those who walked off the map, to go home.
    pub gone: Vec<PersonId>,
    /// Value of what those carried off.
    pub loot: u64,
    /// Too many fell: everyone runs.
    pub routed: bool,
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
            || !self.bands.is_empty()
            || self.world_map.parties.iter().any(|p| {
                p.purpose == Purpose::Raid
                    && !p.homeward
                    && p.days_to_go(&self.world_map) <= RAID_WARNING_DAYS
            })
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
                map.standing[usize::from(faction)] <= RAID_STANDING
                    && map.days_away[usize::from(t)].is_some()
                    && map.knows_of_colony(t)
            })
            .collect()
    }

    /// A raid party is walking toward the colony or fighting in it.
    fn raid_out(&self) -> bool {
        !self.bands.is_empty()
            || self
                .world_map
                .parties
                .iter()
                .any(|p| p.purpose == Purpose::Raid && !p.homeward)
    }

    /// Seasonal odds that a settlement raids: richer colonies, deeper
    /// hostility and nearer settlements raise them.
    pub(super) fn raid_odds(&self, from: SettlementId, wealth: u64) -> f32 {
        let map = &self.world_map;
        let faction = map.settlements[usize::from(from)].faction;
        let anger = f32::from(-map.standing[usize::from(faction)]) / f32::from(-RAID_STANDING);
        let rich = 1.0 + (wealth as f32 / RAID_WEALTH as f32).min(4.0);
        let days = map.days_away[usize::from(from)].unwrap_or(0) as f32;
        (RAID_CHANCE * rich * anger.clamp(1.0, 3.0) / (1.0 + days / 30.0)).min(1.0)
    }

    /// Once a season one hostile settlement may send a band, and only
    /// one raid is out at a time.
    pub(super) fn send_raid(&mut self) {
        if self.lost || self.citizens.is_empty() || self.raid_out() {
            return;
        }
        let wealth = self.wealth();
        let mut rng = Rng::mixed(self.tick ^ RAID_SALT);
        for from in self.raid_sources() {
            let mut adults = self.people.adults_at(Home::Town(from));
            if self.raid_rest.get(&from).is_some_and(|&t| t > self.tick)
                || adults.len() < RAID_MIN_ADULTS
                || !rng.chance(self.raid_odds(from, wealth))
            {
                continue;
            }
            let town = &self.world_map.settlements[usize::from(from)];
            let Some(route) = self.world_map.route((town.x, town.y), self.world_map.site) else {
                continue;
            };
            if route.len() < 2 {
                continue;
            }
            let size = (adults.len() / RAID_SHARE).clamp(2, RAID_MAX);
            let mut band = Vec::with_capacity(size);
            while band.len() < size {
                band.push(adults.swap_remove(rng.range_i32(0, adults.len() as i32) as usize));
            }
            self.set_out(Purpose::Raid, band, from, route);
            let party = self.world_map.parties.last().expect("just set out");
            let days = party.days_to_go(&self.world_map);
            if days <= RAID_WARNING_DAYS {
                let party = party.clone();
                self.note_raid(&party);
            }
            return;
        }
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

    fn begin_raid(&mut self, party: Party, at: Pos) {
        let mut size = 0;
        for &person in &party.members {
            self.raiders.insert(Raider {
                pos: at,
                person,
                band: party.id,
                health: super::fight::HEALTH,
                path: Vec::new(),
                move_cooldown: 0,
                loot: None,
                leaving: false,
            });
            size += 1;
        }
        self.bands.push(Band {
            party: party.id,
            from: party.from,
            route: party.route,
            size,
            age: 0,
            gone: Vec::new(),
            loot: 0,
            routed: false,
        });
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
            if self.raiders.iter().any(|(_, r)| r.band == id) {
                i += 1;
            } else {
                let band = self.bands.remove(i);
                self.band_leaves(band);
            }
        }
    }

    pub(super) fn band_leaves(&mut self, band: Band) {
        let survivors = band.gone.len() as u16;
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
        let lost = band.size - survivors;
        let rest = if lost * 2 >= band.size {
            YEAR_TICKS
        } else {
            SEASON_TICKS
        };
        self.raid_rest.insert(band.from, self.tick + rest);
        if survivors == 0 {
            return;
        }
        let mut route = band.route;
        route.reverse();
        let mut party = Party::new(
            band.party,
            Purpose::Raid,
            band.gone,
            band.from,
            route,
            &self.world_map,
        );
        party.homeward = true;
        self.road_loot.insert(party.id, band.loot);
        self.world_map.parties.push(party);
    }

    /// Survivors reach home with their loot.
    fn settle_raid(&mut self, party: &Party) {
        let faction = self.world_map.settlements[usize::from(party.from)].faction;
        for &p in &party.members {
            self.people
                .resettle(p, Home::Town(party.from), Allegiance::Faction(faction));
        }
        let loot = self.road_loot.remove(&party.id).unwrap_or(0);
        *self.plunder.entry(party.from).or_default() += loot;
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
        self.raiders
            .iter()
            .map(|(_, r)| r.person)
            .chain(self.bands.iter().flat_map(|b| b.gone.iter().copied()))
    }
}
