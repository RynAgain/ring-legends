//! The history pass of worldgen, one year at a time, so a client can run it
//! all at once or watch it unfold. Stopping at year N gives exactly the
//! world a history of N years would (see 14, History seed).

pub(crate) mod deeds;
mod libraries;

use crate::atlas::{Atlas, hash};
use crate::history::Happened;
use crate::people::{Allegiance, Folk, Gone, Home, PersonId, Register};
use crate::road::{self, ROAD_REACH, Road, TOUCH_REACH};
use crate::settlement::{
    Faction, FactionId, Settlement, SettlementId, SettlementKind, SuccessionLaw, TOWN_SPACING,
    neighbours, town_score, warren_score,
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

/// A warren this full may send a band out to pitch a camp. Warrens grow to
/// 50 or 70 living, so this is about when they stop growing.
const SPILL: usize = TOWN_ROOM / 2;
/// Yearly odds that a full warren does.
const CAMP_ODDS: f32 = 0.06;
/// How many steps over land a band will walk to look for a camp site.
const CAMP_REACH: u32 = 12;
/// Households in a band.
const CAMP_BAND: usize = 2;
/// Camps may grow to this many times the number of warrens at year 0.
pub const CAMP_GROWTH: (usize, usize) = (1, 1);
/// The years a pair of realms wait before their seats may be joined: at
/// least this many, and up to `JOIN_SPREAD` more by the pair.
const JOIN_AFTER: i32 = 10;
/// A realm joins one town to its seat in a year of every this many, each
/// realm in a year of its own, so roads take time.
const LINK_EVERY: i32 = 6;
const JOIN_SPREAD: u64 = 40;

pub struct Worldgen {
    atlas: Atlas,
    rng: Rng,
    town_cap: usize,
    camp_cap: usize,
    /// Which regions have a road.
    on_road: Vec<bool>,
    /// Towns joined to their realm's seat by road, and towns no road can
    /// reach.
    linked: Vec<bool>,
    unreachable: Vec<bool>,
    /// Realm pairs whose seats have been looked at, a realm's row by pair.
    joined: Vec<bool>,
}

/// A master wizard names a new master one year in this many.
const NAMING_ONE_IN: u64 = 8;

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
        land.people.pantheon = crate::faith::make_pantheon(history_seed);
        land.people.arts = crate::arts::make_arts(history_seed);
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
        let camp_cap = land.people.warrens.len() * CAMP_GROWTH.0 / CAMP_GROWTH.1;
        let (size, realms) = (land.size, land.factions.len());
        let mut run = Worldgen {
            atlas: land,
            rng,
            town_cap,
            camp_cap,
            on_road: vec![false; (size * size) as usize],
            linked: Vec::new(),
            unreachable: Vec::new(),
            joined: vec![false; realms * realms],
        };
        run.choose_laws();
        run.record_settling();
        run.crown_rulers();
        run.atlas.claim_territory();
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

    /// The world as it would be if history stopped now: the same as
    /// `finish`, but the run goes on.
    pub fn settled(&self) -> Atlas {
        let mut atlas = self.atlas.clone();
        libraries::write_libraries(&mut atlas);
        atlas
    }

    pub fn finish(mut self) -> Atlas {
        libraries::write_libraries(&mut self.atlas);
        self.atlas
    }

    /// One year: deaths, pairings and births, a ruler's heir taking the
    /// seat, and a household perhaps leaving to found a town.
    pub fn step(&mut self) {
        let atlas = &mut self.atlas;
        let rulers = crate::rule::rulers(&atlas.factions);
        atlas.people.pass_year(&mut self.rng, &[], &rulers);
        let seated = crate::rule::succeed(&mut atlas.people, &mut atlas.factions);
        atlas.years = atlas.people.year;
        self.found_towns();
        self.found_camps();
        self.build_roads();
        deeds::year_of_deeds(&mut self.atlas, seated);
        self.keep_order();
        let atlas = &mut self.atlas;
        crate::rule::scramble_ring(&mut atlas.people, &atlas.factions, &atlas.settlements);
        atlas.claim_territory();
    }

    /// The order of master wizards: founded when there is none, and its
    /// masters name new ones. Its own draw, so the rest of history is
    /// the same with or without it.
    fn keep_order(&mut self) {
        let people = &mut self.atlas.people;
        let mut rng = Rng::mixed(hash(self.atlas.history_seed, 41, i64::from(people.year), 0));
        people.keep_order(&mut rng, NAMING_ONE_IN, &|reg, id| {
            crate::derived_arcane(reg, id)
        });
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
                if atlas.people.ring == Some(person) {
                    let what = Happened::RingHeld {
                        realm: f as FactionId,
                        holder: person,
                    };
                    atlas.people.history.push(year, what);
                }
            }
        }
        Self::hand_ring_to_first_realm(atlas);
    }

    /// A world with no elf to be king still has The One: the first
    /// realm's ruler holds it from the first year.
    fn hand_ring_to_first_realm(atlas: &mut Atlas) {
        if atlas.people.ring.is_some() {
            return;
        }
        let year = atlas.people.year;
        let first = atlas.factions.iter().enumerate().find_map(|(f, faction)| {
            let ruler = faction.ruler.filter(|&r| !atlas.people.get(r).demon)?;
            Some((f as FactionId, ruler))
        });
        let Some((realm, holder)) = first else { return };
        atlas.people.ring = Some(holder);
        atlas
            .people
            .history
            .push(year, Happened::RingHeld { realm, holder });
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
            let Some(household) = household_to_send(&atlas.factions, &atlas.people, from, &mut rng)
            else {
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

    /// A warren that is full may send a band to pitch a camp on free ground
    /// nearby. The camp joins the warren's realm. Camps stop at
    /// [`CAMP_GROWTH`] times the warrens, and only warrens send bands.
    fn found_camps(&mut self) {
        let atlas = &mut self.atlas;
        let camps = |atlas: &Atlas| {
            let camp = |s: &&Settlement| s.kind == SettlementKind::Camp;
            atlas.settlements.iter().filter(camp).count()
        };
        if camps(atlas) >= self.camp_cap {
            return;
        }
        let year = atlas.people.year;
        let mut rng = Rng::mixed(hash(atlas.history_seed, 52, i64::from(year), 0));
        let mut room = vec![0usize; atlas.settlements.len()];
        for id in atlas.people.living() {
            if let Home::Town(t) = atlas.people.get(id).home {
                room[usize::from(t)] += 1;
            }
        }
        for from in 0..room.len() as SettlementId {
            let roll = rng.next_f32();
            if atlas.settlements[usize::from(from)].kind != SettlementKind::Warren
                || room[usize::from(from)] < SPILL
                || roll >= CAMP_ODDS
                || atlas
                    .people
                    .lore
                    .at_war(atlas.settlements[usize::from(from)].faction)
                || camps(atlas) >= self.camp_cap
            {
                continue;
            }
            let band = band_to_send(atlas, from, &mut rng);
            let Some((x, y)) = camp_site(atlas, from, &mut rng) else {
                continue;
            };
            if band.is_empty() {
                continue;
            }
            let realm = atlas.settlements[usize::from(from)].faction;
            let place = atlas.settlements.len() as SettlementId;
            let name = crate::names::place_avoiding(
                atlas.factions[usize::from(realm)].folk.tongue(),
                hash(atlas.history_seed, 53, i64::from(place), 0),
                |n| atlas.settlements.iter().any(|t| t.name == n),
            );
            atlas.settlements.push(Settlement {
                name,
                kind: SettlementKind::Camp,
                x,
                y,
                faction: realm,
            });
            atlas.factions[usize::from(realm)].towns.push(place);
            atlas.people.warrens.push(place);
            for &who in &band {
                atlas
                    .people
                    .resettle(who, Home::Town(place), Allegiance::Faction(realm));
            }
            atlas.people.history.push(
                year,
                Happened::CampFounded {
                    place,
                    from,
                    people: band.len() as u16,
                },
            );
        }
    }

    /// Each realm of Men joins one more of its towns to its seat by road
    /// every [`LINK_EVERY`] years, the cheapest way from any town already joined; and once a pair
    /// of realms at peace has lands that touch, their seats are joined.
    fn build_roads(&mut self) {
        let count = self.atlas.settlements.len();
        self.linked.resize(count, false);
        self.unreachable.resize(count, false);
        for f in 0..self.atlas.factions.len() {
            let turn = self.atlas.people.year % LINK_EVERY == (f as i32) % LINK_EVERY;
            if turn && !self.atlas.factions[f].is_warren() {
                self.link_town(f);
            }
        }
        self.join_seats();
    }

    fn link_town(&mut self, realm: usize) {
        let atlas = &self.atlas;
        let towns = &atlas.factions[realm].towns;
        self.linked[usize::from(towns[0])] = true;
        let at = |t: SettlementId| {
            let s = &atlas.settlements[usize::from(t)];
            (s.x, s.y)
        };
        let joined: Vec<SettlementId> = towns
            .iter()
            .copied()
            .filter(|&t| self.linked[usize::from(t)])
            .collect();
        let waiting: Vec<SettlementId> = towns
            .iter()
            .copied()
            .filter(|&t| !self.linked[usize::from(t)] && !self.unreachable[usize::from(t)])
            .collect();
        if waiting.is_empty() {
            return;
        }
        let starts: Vec<_> = joined.iter().map(|&t| at(t)).collect();
        let way = road::cheapest(
            atlas,
            &self.on_road,
            &starts,
            |c| waiting.iter().any(|&t| at(t) == c),
            ROAD_REACH,
        );
        let Some(way) = way else {
            for t in waiting {
                self.unreachable[usize::from(t)] = true;
            }
            return;
        };
        let place = |c| {
            towns
                .iter()
                .copied()
                .find(|&t| at(t) == c)
                .expect("a road ends at a town")
        };
        let (from, to) = (place(way[0]), place(way[way.len() - 1]));
        self.linked[usize::from(to)] = true;
        self.lay(from, to, way);
    }

    fn join_seats(&mut self) {
        let atlas = &self.atlas;
        let year = atlas.people.year;
        let realms = atlas.factions.len();
        for a in 0..realms {
            for b in a + 1..realms {
                let due = JOIN_AFTER
                    + (hash(atlas.history_seed, 54, a as i64, b as i64) % JOIN_SPREAD) as i32;
                let (fa, fb) = (&atlas.factions[a], &atlas.factions[b]);
                if self.joined[a * realms + b] || year < due || fa.is_warren() || fb.is_warren() {
                    continue;
                }
                self.joined[a * realms + b] = true;
                let at = |t: SettlementId| {
                    let s = &atlas.settlements[usize::from(t)];
                    (s.x, s.y)
                };
                let close = |p: SettlementId, q: SettlementId| {
                    let (p, q) = (at(p), at(q));
                    p.0.abs_diff(q.0).max(p.1.abs_diff(q.1)) <= TOUCH_REACH
                };
                let touch = fa
                    .towns
                    .iter()
                    .any(|&p| fb.towns.iter().any(|&q| close(p, q)));
                if atlas.relations.get(a as FactionId, b as FactionId) < 0 || !touch {
                    continue;
                }
                let (seat_a, seat_b) = (fa.towns[0], fb.towns[0]);
                let to = at(seat_b);
                if let Some(way) =
                    road::cheapest(atlas, &self.on_road, &[at(seat_a)], |c| c == to, ROAD_REACH)
                {
                    self.lay(seat_a, seat_b, way);
                    return;
                }
            }
        }
    }

    /// Builds a road along `way` and writes it in the history.
    fn lay(&mut self, from: SettlementId, to: SettlementId, way: Vec<(u32, u32)>) {
        let atlas = &mut self.atlas;
        let size = atlas.size;
        let year = atlas.people.year;
        let bridges = way.iter().filter(|&&(x, y)| atlas.get(x, y).river).count();
        for &(x, y) in &way {
            self.on_road[(y * size + x) as usize] = true;
        }
        atlas.people.history.push(
            year,
            Happened::RoadBuilt {
                from,
                to,
                regions: (way.len() - 1) as u16,
                bridges: bridges as u16,
            },
        );
        atlas.roads.push(Road {
            from,
            to,
            year,
            cells: way,
        });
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
fn household_to_send(
    factions: &[Faction],
    people: &Register,
    town: SettlementId,
    rng: &mut Rng,
) -> Option<Vec<PersonId>> {
    let rulers = crate::rule::rulers(factions);
    let couples: Vec<PersonId> = people
        .adults_at(Home::Town(town))
        .into_iter()
        .filter(|&id| {
            let p = people.get(id);
            p.stage(people.year) >= crate::LifeStage::Adult
                && !p.demon
                && p.partner.is_some()
                && p.allegiance != Allegiance::Colony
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
    family.retain(|&p| {
        p != head
            && people.get(p).home != Home::Colony
            && people.get(p).allegiance != Allegiance::Colony
    });
    family.insert(0, head);
    Some(family)
}

/// Up to [`CAMP_BAND`] households of `warren`, none a ruler's.
fn band_to_send(atlas: &Atlas, warren: SettlementId, rng: &mut Rng) -> Vec<PersonId> {
    let mut band: Vec<PersonId> = Vec::new();
    let mut households = 0;
    for _ in 0..CAMP_BAND * 2 {
        if households == CAMP_BAND {
            break;
        }
        match household_to_send(&atlas.factions, &atlas.people, warren, rng) {
            Some(more) if more.iter().all(|p| !band.contains(p)) => {
                band.extend(more);
                households += 1;
            }
            Some(_) => {}
            None => break,
        }
    }
    band
}

/// Land regions within `reach` steps of land from `from`, nearest first,
/// not within [`TOWN_SPACING`] of any settlement.
fn free_ground(atlas: &Atlas, from: SettlementId, reach: u32) -> Vec<(u32, u32)> {
    let origin = &atlas.settlements[usize::from(from)];
    let size = atlas.size as usize;
    let mut steps = vec![u32::MAX; size * size];
    steps[origin.y as usize * size + origin.x as usize] = 0;
    let mut queue = std::collections::VecDeque::from([(origin.x, origin.y)]);
    let mut free = Vec::new();
    while let Some((x, y)) = queue.pop_front() {
        let here = steps[y as usize * size + x as usize];
        let far = |s: &Settlement| s.x.abs_diff(x).max(s.y.abs_diff(y)) > TOWN_SPACING;
        if here > 0 && atlas.settlements.iter().all(far) {
            free.push((x, y));
        }
        if here == reach {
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
    free
}

/// The best site for a town within [`FOUNDING_REACH`] steps of land from
/// `from`, not within [`TOWN_SPACING`] of any settlement.
fn new_site(atlas: &Atlas, from: SettlementId, rng: &mut Rng) -> Option<(u32, u32)> {
    let mut best: Option<(u32, u64, u32, u32)> = None;
    for (x, y) in free_ground(atlas, from, FOUNDING_REACH) {
        if let Some(score) = town_score(atlas, x, y) {
            let pick = (score, rng.next_u64(), x, y);
            if best.is_none_or(|b| (pick.0, pick.1) > (b.0, b.1)) {
                best = Some(pick);
            }
        }
    }
    best.map(|(_, _, x, y)| (x, y))
}

/// The best site for a goblin camp within [`CAMP_REACH`] steps of land
/// from `from`: high ground if there is any, else anywhere on land.
fn camp_site(atlas: &Atlas, from: SettlementId, rng: &mut Rng) -> Option<(u32, u32)> {
    free_ground(atlas, from, CAMP_REACH)
        .into_iter()
        .map(|(x, y)| (warren_score(atlas, x, y).unwrap_or(0), rng.next_u64(), x, y))
        .max_by_key(|&(score, tie, ..)| (score, tie))
        .map(|(_, _, x, y)| (x, y))
}
