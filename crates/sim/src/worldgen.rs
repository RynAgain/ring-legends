//! The history pass of worldgen, one year at a time, so a client can run it
//! all at once or watch it unfold. Stopping at year N gives exactly the
//! world a history of N years would (see 14, History seed).

pub(crate) mod deeds;
mod libraries;

use crate::atlas::{Atlas, hash};
use crate::history::Happened;
use crate::people::{Allegiance, Folk, Home, PersonId, Register};
use crate::road::{self, ROAD_REACH, Road, TOUCH_REACH};
use crate::settlement::{
    Faction, FactionId, Settlement, SettlementId, SettlementKind, SuccessionLaw, TOWN_SPACING,
    neighbours, town_score, warren_score,
};
use crate::{Rng, TOWN_ROOM};

/// A town this full may send a household out to found another.
const CROWDED: usize = TOWN_ROOM * 7 / 10;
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
    /// Realm pairs whose seats have been looked at.
    joined: std::collections::BTreeSet<(usize, usize)>,
}

/// A master wizard names a new master one year in this many.
const NAMING_ONE_IN: u64 = 8;

/// Most cells from the Men's seat to an elf seat at year 0 over the test
/// seeds (size 129; it was 66 before the nearest realm was made elven).
#[cfg(test)]
const NEAR_ELVES: u32 = 52;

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
        let mut spread = spread_folk(&mut land, history_seed, Folk::Elf);
        spread.extend(spread_folk(&mut land, history_seed, Folk::Men));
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
        land.people.warren_room = land.settings.warren_room();
        land.people.pantheon = crate::faith::make_pantheon(history_seed);
        land.people.arts = crate::arts::make_arts(history_seed);
        land.people.warrens = land
            .settlements
            .iter()
            .enumerate()
            .filter(|(_, s)| s.kind == SettlementKind::Warren)
            .map(|(i, _)| i as SettlementId)
            .collect();
        land.people.goblin_cap =
            Some(land.people.warrens.len() * land.people.warren_room.unwrap_or(TOWN_ROOM));
        let town_cap = land
            .settlements
            .iter()
            .filter(|s| s.kind == SettlementKind::Town)
            .count()
            * TOWN_GROWTH.0
            / TOWN_GROWTH.1;
        let camp_cap = land.people.warrens.len() * CAMP_GROWTH.0 / CAMP_GROWTH.1;
        let size = land.size;
        let mut run = Worldgen {
            atlas: land,
            rng,
            town_cap,
            camp_cap,
            on_road: vec![false; (size * size) as usize],
            linked: Vec::new(),
            unreachable: Vec::new(),
            joined: std::collections::BTreeSet::new(),
        };
        run.choose_laws();
        run.record_settling(&spread);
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
        half_elves_live_among_men_and_elves(atlas, &rulers);
        let seated = crate::rule::succeed(&mut atlas.people, &mut atlas.factions);
        atlas.years = atlas.people.year;
        self.found_towns();
        self.found_camps();
        self.build_roads();
        deeds::year_of_deeds(&mut self.atlas, seated);
        self.keep_order();
        let atlas = &mut self.atlas;
        crate::rule::scramble_ring(&mut atlas.people, &atlas.factions, &atlas.settlements);
        crate::lesser::keep_lesser_rings(&mut atlas.people, &atlas.factions);
        atlas.people.weigh_star(&atlas.factions);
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
    /// Year 0's towns of the land were settled; the elves' spread towns
    /// were founded from their first towns.
    fn record_settling(&mut self, spread: &[(SettlementId, SettlementId)]) {
        let people = &mut self.atlas.people;
        for place in 0..self.atlas.settlements.len() as SettlementId {
            let Some(&(_, from)) = spread.iter().find(|&&(p, _)| p == place) else {
                people.history.push(0, Happened::Settled { place });
                continue;
            };
            let home = Home::Town(place);
            let living = people.living();
            let mut here = living.iter().filter(|&&id| people.get(id).home == home);
            let Some(&by) = here.next() else {
                continue;
            };
            let count = 1 + here.count() as u16;
            people.history.push(
                0,
                Happened::Founded {
                    place,
                    from,
                    by,
                    people: count,
                },
            );
        }
    }

    /// Each faction keeps its people's law, one time in ten another. Goblin
    /// realms are ruled by a demon and keep theirs; orc realms always pass
    /// the seat by challenge.
    fn choose_laws(&mut self) {
        let seed = self.atlas.history_seed;
        for f in 0..self.atlas.factions.len() {
            let usual = SuccessionLaw::usual(self.atlas.factions[f].folk);
            let mut rng = Rng::mixed(hash(seed, 31, f as i64, 0));
            let folk = self.atlas.factions[f].folk;
            let other = rng.chance(0.1) && !self.atlas.factions[f].is_warren() && folk != Folk::Orc;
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
    /// is a man, the First Elven King, who holds the First Star (see 05).
    fn crown_rulers(&mut self) {
        let atlas = &mut self.atlas;
        let mut rng = Rng::mixed(hash(atlas.history_seed, 30, 0, 0));
        for f in 0..atlas.factions.len() {
            let seat = atlas.factions[f].towns[0];
            let allegiance = Allegiance::Faction(f as FactionId);
            let ruler = if atlas.factions[f].is_warren() {
                let demon = atlas
                    .people
                    .add_demon(&mut rng, Home::Town(seat), allegiance);
                deeds::arm_demon(&mut atlas.people, atlas.history_seed, demon, seat);
                Some(demon)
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
        atlas.people.weigh_star(&atlas.factions);
    }

    /// A world with no elf to be king still has the First Star: the first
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
            let place = add_town(atlas, realm, (x, y));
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
        let goblins = atlas
            .people
            .living()
            .into_iter()
            .filter(|&id| atlas.people.get(id).folk == Folk::Goblin)
            .count();
        if atlas.people.goblin_cap.is_some_and(|cap| goblins >= cap) {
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
                if self.joined.contains(&(a, b)) || year < due || fa.is_warren() || fb.is_warren() {
                    continue;
                }
                self.joined.insert((a, b));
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
/// next of dwarves, elves, orcs and wildblood, rotated by the history
/// seed. The three wildblood stocks share one turn, so they hold no more
/// realms than any other folk; which stock a wildblood realm is comes from
/// the seed. Realm 0 stays Men. At least one realm is elven when there are
/// two or more.
fn people_of(atlas: &Atlas, seed: u64) -> Vec<(usize, Folk)> {
    const TURNS: [Folk; 4] = [Folk::Dwarf, Folk::Elf, Folk::Orc, Folk::StagWildblood];
    const STOCKS: [Folk; 3] = [
        Folk::StagWildblood,
        Folk::HareWildblood,
        Folk::BoarWildblood,
    ];
    let offset = (hash(seed, 25, 0, 0) % TURNS.len() as u64) as usize;
    let realms: Vec<usize> = (0..atlas.factions.len())
        .filter(|&f| !atlas.factions[f].is_warren())
        .collect();
    let mut out: Vec<(usize, Folk)> = realms
        .iter()
        .copied()
        .enumerate()
        .skip(1)
        .map(|(i, f)| match TURNS[(offset + i - 1) % TURNS.len()] {
            Folk::StagWildblood => (f, STOCKS[(hash(seed, 56, f as i64, 0) % 3) as usize]),
            folk => (f, folk),
        })
        .collect();
    if realms.len() >= 2 && !out.iter().any(|&(_, folk)| folk == Folk::Elf) {
        out[0].1 = Folk::Elf;
    }
    near_the_men(atlas, &mut out);
    out
}

/// Cells from the seat of realm `f` to the seat of realm `g`.
fn seats_apart(atlas: &Atlas, f: usize, g: usize) -> u32 {
    let seat = |f: usize| {
        let s = &atlas.settlements[usize::from(atlas.factions[f].towns[0])];
        (s.x, s.y)
    };
    deeds::cells_apart(seat(f), seat(g))
}

/// Year 0: the realm whose seat lies nearest the Men's (realm 0) is made
/// elven, by swapping its folk with an elf realm's, so the Men always
/// have elves for neighbours (they pair across and start level).
fn near_the_men(atlas: &Atlas, out: &mut [(usize, Folk)]) {
    let Some(nearest) = (0..out.len()).min_by_key(|&i| (seats_apart(atlas, 0, out[i].0), i)) else {
        return;
    };
    if out[nearest].1 == Folk::Elf {
        return;
    }
    if let Some(elf) = out.iter().position(|&(_, folk)| folk == Folk::Elf) {
        out[elf].1 = out[nearest].1;
        out[nearest].1 = Folk::Elf;
    }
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

/// A new town of `realm` at `at`, named in the realm's tongue.
fn add_town(atlas: &mut Atlas, realm: FactionId, (x, y): (u32, u32)) -> SettlementId {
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
    place
}

/// Every grown half-elf lives in a town of men or of elves: one anywhere
/// else goes to the nearest, with their partner. A ruler stays, and so
/// does the partner of one.
fn half_elves_live_among_men_and_elves(atlas: &mut Atlas, rulers: &[PersonId]) {
    let year = atlas.people.year;
    let kin_town = |atlas: &Atlas, t: SettlementId| {
        let s = &atlas.settlements[usize::from(t)];
        s.kind == SettlementKind::Town
            && matches!(
                atlas.factions[usize::from(s.faction)].folk,
                Folk::Men | Folk::Elf
            )
            && !atlas.people.lore.is_ruin(t)
    };
    let towns: Vec<SettlementId> = (0..atlas.settlements.len() as SettlementId)
        .filter(|&t| kin_town(atlas, t))
        .collect();
    let place = |atlas: &Atlas, t: SettlementId| {
        let s = &atlas.settlements[usize::from(t)];
        (s.x, s.y)
    };
    for id in atlas.people.living() {
        let p = atlas.people.get(id);
        let Home::Town(from) = p.home else {
            continue;
        };
        let partner = p.partner;
        if p.folk != Folk::HalfElf
            || p.age(year) < Folk::HalfElf.adult_age()
            || !matches!(p.allegiance, Allegiance::Faction(_))
            || kin_town(atlas, from)
            || [Some(id), partner]
                .iter()
                .flatten()
                .any(|q| rulers.contains(q))
        {
            continue;
        }
        let Some(&to) = (towns.iter())
            .min_by_key(|&&t| (deeds::cells_apart(place(atlas, from), place(atlas, t)), t))
        else {
            continue;
        };
        let realm = atlas.settlements[usize::from(to)].faction;
        for q in [Some(id), partner].into_iter().flatten() {
            atlas
                .people
                .resettle(q, Home::Town(to), Allegiance::Faction(realm));
        }
    }
}

/// Year 0: the realms of `folk` (elves or Men) gain towns beside their
/// own until there is one for every town-start share of the folk's
/// genesis pool, so the many first people are not packed into a town or
/// two. Gives each new town and the town it was founded from.
fn spread_folk(atlas: &mut Atlas, seed: u64, folk: Folk) -> Vec<(SettlementId, SettlementId)> {
    let mut rng = Rng::mixed(hash(seed, 55, folk as i64, 0));
    let (pool, per_town) = folk.genesis_pool().expect("a folk with a genesis pool");
    let want = pool.div_ceil(per_town) as usize;
    let elf_town = |atlas: &Atlas, s: &Settlement| {
        s.kind == SettlementKind::Town && atlas.factions[usize::from(s.faction)].folk == folk
    };
    let mut towns: Vec<SettlementId> = (0..atlas.settlements.len() as SettlementId)
        .filter(|&t| elf_town(atlas, &atlas.settlements[usize::from(t)]))
        .collect();
    let (mut tried, mut spread) = (0, Vec::new());
    while !towns.is_empty() && towns.len() < want && tried < towns.len() {
        let from = towns[(towns.len() + tried) % towns.len()];
        match new_site(atlas, from, &mut rng) {
            Some(at) => {
                let realm = atlas.settlements[usize::from(from)].faction;
                let place = add_town(atlas, realm, at);
                towns.push(place);
                spread.push((place, from));
                tried = 0;
            }
            None => tried += 1,
        }
    }
    spread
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::Sex;

    #[test]
    fn orc_realms_always_follow_the_strongest() {
        let mut seen = 0;
        for seed in 1..=40 {
            let mut run = Worldgen::start(Atlas::generate_land(seed, crate::ATLAS_SIZES[1]), seed);
            run.choose_laws();
            for f in &run.atlas.factions {
                if f.folk == Folk::Orc {
                    seen += 1;
                    assert_eq!(f.law, SuccessionLaw::Strongest);
                }
            }
        }
        assert!(seen > 3, "{seen}");
    }

    #[test]
    fn a_grown_half_elf_lives_only_in_a_town_of_men_or_elves() {
        let mut run = Worldgen::start(Atlas::generate_land(1, crate::ATLAS_SIZES[1]), 1);
        let atlas = &mut run.atlas;
        let realm_folk = |atlas: &Atlas, t: SettlementId| {
            atlas.factions[usize::from(atlas.settlements[usize::from(t)].faction)].folk
        };
        let town_of = |atlas: &Atlas, folk: Folk| {
            (0..atlas.settlements.len() as SettlementId)
                .find(|&t| {
                    atlas.settlements[usize::from(t)].kind == SettlementKind::Town
                        && realm_folk(atlas, t) == folk
                })
                .expect("a town")
        };
        let (dwarf_town, elf_town) = (town_of(atlas, Folk::Dwarf), town_of(atlas, Folk::Elf));
        let living = atlas.people.living();
        let find = |atlas: &Atlas, folk: Folk, sex: Sex| {
            *(living.iter())
                .find(|&&id| {
                    let p = atlas.people.get(id);
                    p.folk == folk && p.sex == sex && p.partner.is_none()
                })
                .expect("one")
        };
        let (elf, man) = (
            find(atlas, Folk::Elf, Sex::Female),
            find(atlas, Folk::Men, Sex::Male),
        );
        let half_elf = |people: &mut Register, rng: &mut Rng| {
            for _ in 0..200 {
                let child = people.birth(elf, Some(man), rng);
                if people.get(child).folk == Folk::HalfElf {
                    return child;
                }
            }
            panic!("no half-elf in 200 births")
        };
        let mut rng = Rng::new(3);
        let (wed, alone, stays, young) = (
            half_elf(&mut atlas.people, &mut rng),
            half_elf(&mut atlas.people, &mut rng),
            half_elf(&mut atlas.people, &mut rng),
            {
                atlas.people.year += 1;
                half_elf(&mut atlas.people, &mut rng)
            },
        );
        atlas.people.year += Folk::HalfElf.adult_age() - 1;
        let dwarf_home = Home::Town(dwarf_town);
        let dwarf_realm = Allegiance::Faction(atlas.settlements[usize::from(dwarf_town)].faction);
        for q in [wed, alone, young] {
            atlas.people.resettle(q, dwarf_home, dwarf_realm);
        }
        let elf_realm = Allegiance::Faction(atlas.settlements[usize::from(elf_town)].faction);
        atlas
            .people
            .resettle(stays, Home::Town(elf_town), elf_realm);
        let partner = find(atlas, Folk::Men, Sex::Female);
        atlas.people.pair(wed, partner);
        atlas.people.resettle(partner, dwarf_home, dwarf_realm);
        half_elves_live_among_men_and_elves(atlas, &[]);
        assert_eq!(atlas.people.get(young).home, dwarf_home, "not grown yet");
        assert_eq!(atlas.people.get(stays).home, Home::Town(elf_town));
        let at = |t: SettlementId| {
            let s = &atlas.settlements[usize::from(t)];
            (s.x, s.y)
        };
        let nearest = (0..atlas.settlements.len() as SettlementId)
            .filter(|&t| {
                atlas.settlements[usize::from(t)].kind == SettlementKind::Town
                    && matches!(realm_folk(atlas, t), Folk::Men | Folk::Elf)
            })
            .min_by_key(|&t| (deeds::cells_apart(at(dwarf_town), at(t)), t))
            .expect("a town of men or elves");
        for q in [wed, alone, partner] {
            let p = atlas.people.get(q);
            assert_eq!(p.home, Home::Town(nearest), "{}", p.name());
            let realm = atlas.settlements[usize::from(nearest)].faction;
            assert_eq!(p.allegiance, Allegiance::Faction(realm));
        }
        atlas.people.resettle(alone, dwarf_home, dwarf_realm);
        half_elves_live_among_men_and_elves(atlas, &[alone]);
        assert_eq!(atlas.people.get(alone).home, dwarf_home, "a ruler stays");
    }

    #[test]
    fn no_camp_is_pitched_while_the_goblins_are_at_their_cap() {
        let settings = crate::WorldSettings {
            warrens: Some(3),
            warren_room: Some(300),
            ..crate::WorldSettings::default()
        };
        let made =
            |seed: u64| Worldgen::start(Atlas::generate_land_with(seed, 65, settings), seed + 10);
        let camps = |run: &Worldgen| {
            run.atlas
                .settlements
                .iter()
                .filter(|s| s.kind == SettlementKind::Camp)
                .count()
        };
        let goblins = |run: &Worldgen| {
            let a = &run.atlas;
            a.people
                .living()
                .into_iter()
                .filter(|&id| a.people.get(id).folk == Folk::Goblin)
                .count()
        };
        const MAX_YEARS: i32 = 250;
        let mut checked = false;
        for seed in 1..=6 {
            let mut free = made(seed);
            for _ in 0..MAX_YEARS {
                if camps(&free) > 0 {
                    break;
                }
                free.step();
            }
            assert!(free.year() <= MAX_YEARS, "seed {seed}: history overran");
            if camps(&free) == 0 {
                continue;
            }
            let mut held = made(seed);
            for _ in 0..MAX_YEARS {
                if held.year() >= free.year() - 1 {
                    break;
                }
                held.step();
            }
            assert_eq!(held.year(), free.year() - 1, "seed {seed}: years must pass");
            held.atlas.people.goblin_cap = Some(goblins(&held));
            held.step();
            assert_eq!(camps(&held), 0, "seed {seed}: a camp at the cap");
            checked = true;
            break;
        }
        assert!(checked, "no seed founded a camp to compare with");
    }

    fn start_of(seed: u64, size: u32) -> Atlas {
        Worldgen::start(Atlas::generate_land(seed, size), seed).atlas
    }

    /// Cells from the Men's seat to the nearest elf seat, and to the
    /// nearest realm of any folk.
    fn men_to_elves_and_neighbours(atlas: &Atlas) -> (Option<u32>, u32) {
        let apart = |f: usize| seats_apart(atlas, 0, f);
        let others = (1..atlas.factions.len()).filter(|&f| !atlas.factions[f].is_warren());
        let elves = others
            .clone()
            .filter(|&f| atlas.factions[f].folk == Folk::Elf);
        (elves.map(apart).min(), others.map(apart).min().unwrap_or(0))
    }

    #[test]
    fn the_realm_nearest_the_men_is_elven_whatever_the_seed() {
        for size in crate::ATLAS_SIZES {
            for seed in 1..=30 {
                let atlas = start_of(seed, size);
                let (elves, nearest) = men_to_elves_and_neighbours(&atlas);
                assert_eq!(atlas.factions[0].folk, Folk::Men);
                assert_eq!(elves, Some(nearest), "seed {seed} size {size}");
            }
        }
    }

    #[test]
    fn the_mens_seat_lies_within_a_few_days_of_an_elf_seat() {
        let mut far = 0;
        for seed in 1..=30 {
            let atlas = start_of(seed, crate::ATLAS_SIZES[1]);
            let (elves, _) = men_to_elves_and_neighbours(&atlas);
            far = far.max(elves.expect("an elf realm"));
        }
        assert!(far <= NEAR_ELVES, "{far}");
    }

    #[test]
    fn men_and_elves_both_start_with_a_town_for_every_share() {
        for seed in 1..=10 {
            let atlas = start_of(seed, crate::ATLAS_SIZES[1]);
            for folk in [Folk::Men, Folk::Elf] {
                let towns = atlas
                    .settlements
                    .iter()
                    .filter(|s| {
                        s.kind == SettlementKind::Town
                            && atlas.factions[usize::from(s.faction)].folk == folk
                    })
                    .count();
                let (pool, per_town) = folk.genesis_pool().unwrap();
                assert!(
                    towns >= pool.div_ceil(per_town) as usize,
                    "{folk:?} {towns}"
                );
                let living = atlas.people.living_by_folk()[match folk {
                    Folk::Men => 0,
                    _ => 2,
                }];
                assert_eq!(living, pool, "seed {seed} {folk:?}");
            }
        }
    }
}
