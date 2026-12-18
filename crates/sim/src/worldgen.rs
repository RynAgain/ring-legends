//! The history pass of worldgen, one year at a time, so a client can run it
//! all at once or watch it unfold. Stopping at year N gives exactly the
//! world a history of N years would (see 14, History seed).

use crate::atlas::{Atlas, hash};
use crate::history::Happened;
use crate::people::{ADULT_AGE, Allegiance, Folk, Home, PersonId, Register};
use crate::settlement::{
    FactionId, Settlement, SettlementId, SettlementKind, SuccessionLaw, TOWN_SPACING, neighbours,
    town_score,
};
use crate::{Rng, TOWN_ROOM};

/// A town this full may send a household out to found another.
const CROWDED: usize = TOWN_ROOM * 2 / 5;
/// Yearly odds that a crowded town does.
const FOUNDING_ODDS: f32 = 0.04;
/// How many steps over land a household will walk to look for a site.
const FOUNDING_REACH: u32 = 12;
/// Towns of Men may grow to this many times their number at year 0.
pub const TOWN_GROWTH: (usize, usize) = (3, 2);

pub struct Worldgen {
    atlas: Atlas,
    rng: Rng,
    town_cap: usize,
}

impl Worldgen {
    /// Year 0: the peoples, their laws, the first families and the first
    /// rulers, set on `land` by `history_seed`.
    pub fn start(mut land: Atlas, history_seed: u64) -> Worldgen {
        land.history_seed = history_seed;
        land.years = 0;
        for (f, folk) in people_of(&land, history_seed) {
            land.factions[f].folk = folk;
        }
        rename_by_folk(&mut land, history_seed);
        let founders: Vec<_> = land
            .settlements
            .iter()
            .map(|town| {
                let folk = land.factions[usize::from(town.faction)].folk;
                (folk, Allegiance::Faction(town.faction))
            })
            .collect();
        let (people, rng) = Register::genesis(history_seed, &founders);
        land.people = people;
        land.people.warrens = land
            .settlements
            .iter()
            .enumerate()
            .filter(|(_, s)| s.kind == SettlementKind::Warren)
            .map(|(i, _)| i as SettlementId)
            .collect();
        let town_cap = land
            .settlements
            .iter()
            .filter(|s| s.kind == SettlementKind::Town)
            .count()
            * TOWN_GROWTH.0
            / TOWN_GROWTH.1;
        let mut run = Worldgen {
            atlas: land,
            rng,
            town_cap,
        };
        run.choose_laws();
        run.record_settling();
        run.crown_rulers();
        run
    }

    /// The year it is now; 0 before the first step.
    pub fn year(&self) -> i32 {
        self.atlas.people.year
    }

    /// The world as it stands this year.
    pub fn atlas(&self) -> &Atlas {
        &self.atlas
    }

    pub fn finish(self) -> Atlas {
        self.atlas
    }

    /// One year: deaths, pairings and births, a ruler's heir taking the
    /// seat, and a household perhaps leaving to found a town.
    pub fn step(&mut self) {
        let atlas = &mut self.atlas;
        let rulers = crate::rule::rulers(&atlas.factions);
        atlas.people.pass_year(&mut self.rng, &[], &rulers);
        crate::rule::succeed(&mut atlas.people, &mut atlas.factions);
        atlas.years = atlas.people.year;
        self.found_towns();
    }

    /// Every town and warren stands from year 0; the ones history adds are
    /// written when they are founded.
    fn record_settling(&mut self) {
        for place in 0..self.atlas.settlements.len() as SettlementId {
            self.atlas
                .people
                .history
                .push(0, Happened::Settled { place });
        }
    }

    /// Each faction keeps its people's law, one time in ten another. Goblin
    /// realms are ruled by a demon and keep theirs.
    fn choose_laws(&mut self) {
        let seed = self.atlas.history_seed;
        for f in 0..self.atlas.factions.len() {
            let usual = SuccessionLaw::usual(self.atlas.factions[f].folk);
            let mut rng = Rng::mixed(hash(seed, 31, f as i64, 0));
            let other = rng.chance(0.1) && !self.atlas.factions[f].is_warren();
            let others: Vec<_> = SuccessionLaw::ALL
                .into_iter()
                .filter(|&l| l != usual)
                .collect();
            let pick = rng.range_i32(0, others.len() as i32) as usize;
            self.atlas.factions[f].law = if other { others[pick] } else { usual };
        }
    }

    /// Gives every faction its first ruler: a demon for each goblin
    /// faction, an adult of the seat for the rest; the first elf realm's
    /// is a man, the First Elven King, who holds The One (see 05).
    fn crown_rulers(&mut self) {
        let atlas = &mut self.atlas;
        let mut rng = Rng::mixed(hash(atlas.history_seed, 30, 0, 0));
        for f in 0..atlas.factions.len() {
            let seat = atlas.factions[f].towns[0];
            let allegiance = Allegiance::Faction(f as FactionId);
            let ruler = if atlas.factions[f].is_warren() {
                Some(
                    atlas
                        .people
                        .add_demon(&mut rng, Home::Town(seat), allegiance),
                )
            } else {
                let king = atlas.first_elven_king.is_none() && atlas.factions[f].folk == Folk::Elf;
                let ruler = if king {
                    atlas.people.first_king(seat, allegiance)
                } else {
                    atlas
                        .people
                        .first_ruler(seat, atlas.factions[f].folk, false)
                };
                if king {
                    atlas.first_elven_king = ruler;
                    atlas.people.ring = ruler;
                }
                ruler
            };
            atlas.factions[f].ruler = ruler;
            if let Some(person) = ruler {
                let year = atlas.people.year;
                atlas.people.history.push(
                    year,
                    Happened::Crowned {
                        realm: f as FactionId,
                        person,
                        at: seat,
                    },
                );
            }
        }
    }

    /// A crowded town may send a household to settle new ground, joining
    /// the realm of the town it left. New towns stop at [`TOWN_GROWTH`]
    /// times the towns of year 0.
    fn found_towns(&mut self) {
        let atlas = &mut self.atlas;
        let year = atlas.people.year;
        let mut rng = Rng::mixed(hash(atlas.history_seed, 51, i64::from(year), 0));
        let mut room = vec![0usize; atlas.settlements.len()];
        for id in atlas.people.living() {
            if let Home::Town(t) = atlas.people.get(id).home {
                room[usize::from(t)] += 1;
            }
        }
        for from in 0..room.len() as SettlementId {
            let towns = atlas
                .settlements
                .iter()
                .filter(|s| s.kind == SettlementKind::Town)
                .count();
            let origin = &atlas.settlements[usize::from(from)];
            let roll = rng.next_f32();
            if towns >= self.town_cap
                || origin.kind != SettlementKind::Town
                || room[usize::from(from)] < CROWDED
                || roll >= FOUNDING_ODDS
            {
                continue;
            }
            let Some(household) = household_to_send(atlas, from, &mut rng) else {
                continue;
            };
            let Some((x, y)) = new_site(atlas, from, &mut rng) else {
                continue;
            };
            let realm = atlas.settlements[usize::from(from)].faction;
            let place = atlas.settlements.len() as SettlementId;
            let name = crate::names::place_avoiding(
                atlas.factions[usize::from(realm)].folk.tongue(),
                hash(atlas.history_seed, 28, i64::from(place), 0),
                |n| atlas.settlements.iter().any(|t| t.name == n),
            );
            atlas.settlements.push(Settlement {
                name,
                kind: SettlementKind::Town,
                x,
                y,
                faction: realm,
            });
            atlas.factions[usize::from(realm)].towns.push(place);
            for &who in &household {
                atlas
                    .people
                    .resettle(who, Home::Town(place), Allegiance::Faction(realm));
            }
            atlas.people.history.push(
                year,
                Happened::Founded {
                    place,
                    from,
                    by: household[0],
                    people: household.len() as u16,
                },
            );
        }
    }
}

/// Realms and towns of other folk than Men were named before their folk was
/// known; they take names in their own tongue now.
fn rename_by_folk(land: &mut Atlas, seed: u64) {
    for f in 0..land.factions.len() {
        let faction = &land.factions[f];
        if faction.folk != Folk::Men && !faction.is_warren() {
            let name = crate::names::realm_avoiding(
                faction.folk.tongue(),
                hash(seed, 30, f as i64, 0),
                |n| {
                    let mut others = land.factions.iter().enumerate();
                    others.any(|(i, other)| i != f && other.name == n)
                },
            );
            land.factions[f].name = name;
        }
    }
    for i in 0..land.settlements.len() {
        let town = &land.settlements[i];
        let folk = land.factions[usize::from(town.faction)].folk;
        if folk != Folk::Men && town.kind == SettlementKind::Town {
            let name =
                crate::names::place_avoiding(folk.tongue(), hash(seed, 29, i as i64, 0), |n| {
                    let mut others = land.settlements.iter().enumerate();
                    others.any(|(j, other)| j != i && other.name == n)
                });
            land.settlements[i].name = name;
        }
    }
}

/// The people each realm of Men's neighbours are: realm `f` gets the
/// folk `others` rotated by the history seed. Realm 0 stays Men. At least
/// one realm is elven when there are two or more.
fn people_of(atlas: &Atlas, seed: u64) -> Vec<(usize, Folk)> {
    let others: Vec<Folk> = Folk::ALL[1..]
        .iter()
        .copied()
        .filter(|&f| f != Folk::Goblin)
        .collect();
    let offset = (hash(seed, 25, 0, 0) % others.len() as u64) as usize;
    let realms: Vec<usize> = (0..atlas.factions.len())
        .filter(|&f| !atlas.factions[f].is_warren())
        .collect();
    let mut out: Vec<(usize, Folk)> = realms
        .iter()
        .copied()
        .enumerate()
        .skip(1)
        .map(|(i, f)| (f, others[(offset + i - 1) % others.len()]))
        .collect();
    if realms.len() >= 2 && !out.iter().any(|&(_, folk)| folk == Folk::Elf) {
        out[0].1 = Folk::Elf;
    }
    out
}

/// A couple of `town` (adults, not a ruler) and their children at home,
/// the person to name as the founder first.
fn household_to_send(atlas: &Atlas, town: SettlementId, rng: &mut Rng) -> Option<Vec<PersonId>> {
    let rulers = crate::rule::rulers(&atlas.factions);
    let people = &atlas.people;
    let couples: Vec<PersonId> = people
        .adults_at(Home::Town(town))
        .into_iter()
        .filter(|&id| {
            let p = people.get(id);
            p.age(people.year) >= ADULT_AGE && !p.demon && p.partner.is_some()
        })
        .filter(|id| {
            people
                .household(*id)
                .iter()
                .all(|m| !rulers.contains(m) && people.get(*m).home == Home::Town(town))
        })
        .collect();
    if couples.is_empty() {
        return None;
    }
    let head = couples[rng.range_i32(0, couples.len() as i32) as usize];
    let mut family = people.family(head);
    family.retain(|&p| p != head);
    family.insert(0, head);
    Some(family)
}

/// The best site within [`FOUNDING_REACH`] steps of land from `from`, not
/// within [`TOWN_SPACING`] of any settlement.
fn new_site(atlas: &Atlas, from: SettlementId, rng: &mut Rng) -> Option<(u32, u32)> {
    let origin = &atlas.settlements[usize::from(from)];
    let size = atlas.size as usize;
    let mut steps = vec![u32::MAX; size * size];
    let start = origin.y as usize * size + origin.x as usize;
    steps[start] = 0;
    let mut queue = std::collections::VecDeque::from([(origin.x, origin.y)]);
    let mut best: Option<(u32, u64, u32, u32)> = None;
    while let Some((x, y)) = queue.pop_front() {
        let here = steps[y as usize * size + x as usize];
        let far = |s: &Settlement| s.x.abs_diff(x).max(s.y.abs_diff(y)) > TOWN_SPACING;
        if here > 0
            && atlas.settlements.iter().all(far)
            && let Some(score) = town_score(atlas, x, y)
        {
            let pick = (score, rng.next_u64(), x, y);
            if best.is_none_or(|b| (pick.0, pick.1) > (b.0, b.1)) {
                best = Some(pick);
            }
        }
        if here == FOUNDING_REACH {
            continue;
        }
        for (nx, ny) in neighbours(atlas.size, x, y) {
            let cell = &mut steps[ny as usize * size + nx as usize];
            if *cell == u32::MAX && !atlas.get(nx, ny).biome.is_water() {
                *cell = here + 1;
                queue.push_back((nx, ny));
            }
        }
    }
    best.map(|(_, _, x, y)| (x, y))
}
