//! The deeds of the history, once a year after the quiet work of
//! worldgen: figures want things and hold grudges, realms go to war over
//! them, towns are ruined and settled again, and great works are made,
//! taken and lost. All of it is abstract: no armies, only the size of
//! towns and the real people who die (see 02, History).

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::Biome;
use crate::LifeStage;
use crate::army::{ARMY_MAX, Army, ArmyGoal, clash};
use crate::beast::{BEAST_NAMES, BeastKind, Megabeast};
use crate::grievance::Grievance;
use crate::history::{Mark, Method, Motive};
use crate::lore::{Artifact, Cause, Goal, GoalKind, Grudge, Holder, Ruin, War, Work};
use crate::names::Tongue;
use crate::people::{DeathCause, Sex};
use crate::rule::Succeeded;
use crate::settlement::{Faction, Relations, WARREN_STANDING};

/// Towns of two realms this near may fight.
const WAR_REACH: u32 = 30;
/// Years after a peace before the same two realms may fight again.
const TRUCE: i32 = 20;
const LONGEST_WAR: i32 = 10;
/// Yearly odds that a realm near a warren sends a hunt against it. Nobody
/// makes peace with goblins, so the hunts never rest long.
const HUNT_ODDS: f32 = 0.08;
/// Years a hunt rides before it is called off and may be raised again.
const HUNT_YEARS: i32 = 4;
const BITTER_ODDS: f32 = 0.02;
const WRONG_ODDS: f32 = 0.025;
/// Realms rally this many times their numbers against a warren.
const HUNTERS_RALLY: (usize, usize) = (5, 2);
/// A warren realm with fewer adults than this is left alone.
/// Adults below which a hunt leaves a warren be, so a last handful is not
/// chased down by the hunt itself (a battle may still wipe one out).
const HUNT_SPARES: usize = 24;
/// Odds a decisive hunt that takes a warren's seat kills its demon king.
const DEMON_SLAIN_ODDS: f32 = 0.08;
/// Odds an old orc of a realm in a battle falls in it.
const SEEKER_FALLS: f32 = 0.9;
/// Yearly odds an old orc of a realm at peace goes after a megabeast or a
/// warren.
const SEEKER_RAIDS: f32 = 0.35;
/// An old orc comes very armed: in a battle he counts as this many adults
/// in his realm's army.
const SEEKER_WEIGHT: usize = 4;
/// Years a ruin lies empty before anyone comes back.
const RUIN_WAIT: i32 = 8;
const MOST_GRUDGES: usize = 64;
pub(crate) const EPITHETS: [&str; 12] = [
    "Silver", "Winter", "Ember", "Oath", "Dawn", "Hollow", "Thorn", "Iron", "Star", "Ash", "Grief",
    "Moon",
];

/// What the deeds work on: the places, realms and people of a world. A
/// worldgen run lends its atlas; a colony lends its own copy, so the same
/// deeds run in play (see 07, background world).
pub(crate) struct Realms<'a> {
    pub settlements: &'a mut Vec<Settlement>,
    pub factions: &'a mut Vec<Faction>,
    pub relations: &'a Relations,
    pub people: &'a mut Register,
    pub history_seed: u64,
    /// Towns the colony conquered: part of its realm now, so no deed
    /// ruins them or moves their people out.
    pub held: &'a [SettlementId],
}

impl<'a> Realms<'a> {
    pub fn of(atlas: &'a mut Atlas) -> Realms<'a> {
        Realms {
            settlements: &mut atlas.settlements,
            factions: &mut atlas.factions,
            relations: &atlas.relations,
            people: &mut atlas.people,
            history_seed: atlas.history_seed,
            held: &[],
        }
    }
}

/// The steps of a year of deeds, in order; play runs one a tick.
pub(crate) const STEPS: u8 = 9;

/// The random stream of one year's deeds, shared by all its steps.
pub(crate) fn year_rng(history_seed: u64, year: i32) -> Rng {
    Rng::mixed(hash(history_seed, 60, i64::from(year), 0))
}

/// One year of deeds. `seated` holds the rulers who took a seat this year
/// and grows with any that take one because of what happens here.
pub(super) fn year_of_deeds(atlas: &mut Atlas, mut seated: Vec<Succeeded>) {
    wake_beasts(atlas);
    roam_beasts(atlas);
    break_into_caverns(atlas);
    dig_too_deep(atlas);
    let mut realms = Realms::of(atlas);
    let mut rng = year_rng(realms.history_seed, realms.people.year);
    for step in 0..STEPS {
        run_step(&mut realms, step, &mut rng, &mut seated);
    }
}

/// Step `step` of the year's deeds.
pub(crate) fn run_step(atlas: &mut Realms, step: u8, rng: &mut Rng, seated: &mut Vec<Succeeded>) {
    match step {
        0 => drop_stale(atlas),
        1 => wars(atlas, rng, seated),
        2 => betrayals(atlas, rng, seated),
        3 => reclaim_ruins(atlas, rng),
        4 => make_works(atlas, rng),
        5 => move_works(atlas, rng),
        6 => rival_grudges(atlas, seated),
        7 => ravage(atlas, rng),
        _ => {
            choose_goals(atlas, rng);
            // Wars and ravages above can kill a holder after step 0 ran.
            drop_stale(atlas);
        }
    }
}

fn apart(a: &Settlement, b: &Settlement) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

fn realm_of(atlas: &Realms, who: PersonId) -> Option<FactionId> {
    match atlas.people.get(who).allegiance {
        Allegiance::Faction(f) => Some(f),
        _ => None,
    }
}

fn grown_and_alive(atlas: &Realms, who: PersonId) -> bool {
    let p = atlas.people.get(who);
    p.alive() && p.stage(atlas.people.year) >= LifeStage::Adult
}

fn is_ruler(atlas: &Realms, who: PersonId) -> bool {
    atlas.factions.iter().any(|f| f.ruler == Some(who))
}

fn ruler_of(atlas: &Realms, realm: FactionId) -> Option<PersonId> {
    atlas.factions[usize::from(realm)]
        .ruler
        .filter(|&r| atlas.people.get(r).alive())
}

/// Whether `who` lives in the colony, which the realms' deeds never touch.
fn in_colony(people: &Register, who: PersonId) -> bool {
    let p = people.get(who);
    p.home == Home::Colony || p.allegiance == Allegiance::Colony
}

fn add_grudge(atlas: &mut Realms, holder: PersonId, against: PersonId, cause: Cause) {
    note_grudge(atlas.people, holder, against, cause);
}

/// Writes a grudge into the lore, once per pair, forgetting the oldest
/// when the list is full. Play uses it for kin of raiders the colony slew.
pub(crate) fn note_grudge(
    people: &mut Register,
    holder: PersonId,
    against: PersonId,
    cause: Cause,
) {
    let year = people.year;
    let lore = &mut people.lore;
    if holder == against
        || lore
            .grudges
            .iter()
            .any(|g| g.holder == holder && g.against == against)
    {
        return;
    }
    if lore.grudges.len() >= MOST_GRUDGES {
        lore.grudges.remove(0);
    }
    lore.grudges.push(Grudge {
        holder,
        against,
        cause,
        since: year,
    });
}

/// Forgets figures who died and wishes that came true or lost their point.
fn drop_stale(atlas: &mut Realms) {
    let people = &atlas.people;
    let alive = |p: PersonId| people.get(p).alive();
    let ruling = |p: PersonId| atlas.factions.iter().any(|f| f.ruler == Some(p));
    let ruins = &people.lore.ruins;
    let keep = |g: &Goal| {
        alive(g.who)
            && match g.kind {
                GoalKind::GainSeat { .. } => !ruling(g.who),
                GoalKind::Avenge { target } => alive(target),
                GoalKind::Reclaim { place } => ruins.iter().any(|r| r.place == place),
                GoalKind::GreatWork => true,
            }
    };
    let goals: Vec<Goal> = people.lore.goals.iter().copied().filter(keep).collect();
    let grudges: Vec<Grudge> = people
        .lore
        .grudges
        .iter()
        .copied()
        .filter(|g| alive(g.holder) && alive(g.against))
        .collect();
    atlas.people.lore.goals = goals;
    atlas.people.lore.grudges = grudges;
}

/// Kin of a ruler who lost the seat to someone else hold it against them.
fn rival_grudges(atlas: &mut Realms, seated: &[Succeeded]) {
    for s in seated {
        let rivals: Vec<PersonId> = atlas
            .people
            .family(s.old)
            .into_iter()
            .filter(|&k| k != s.new && k != s.old && grown_and_alive(atlas, k))
            .filter(|&k| realm_of(atlas, k) == Some(s.faction))
            .take(2)
            .collect();
        for k in rivals {
            add_grudge(atlas, k, s.new, Cause::RivalCrowned);
        }
    }
}

/// Who might want something: rulers, named heirs, the ring's holder,
/// whoever holds a grudge, and now and then the long-lived.
fn figures(atlas: &Realms) -> BTreeSet<PersonId> {
    let mut out: BTreeSet<PersonId> = BTreeSet::new();
    for f in atlas.factions.iter() {
        out.extend(f.ruler);
        out.extend(f.named_heir);
    }
    out.extend(atlas.people.ring);
    out.extend(atlas.people.lore.grudges.iter().map(|g| g.holder));
    if atlas.people.year % 10 == 0 {
        let year = atlas.people.year;
        let old = atlas.people.living().into_iter().filter(|&id| {
            let p = atlas.people.get(id);
            !p.demon && p.age(year) >= p.folk.old_age()
        });
        out.extend(old.take(4));
    }
    out.retain(|&p| grown_and_alive(atlas, p));
    out
}

fn works_wanted(atlas: &Realms) -> usize {
    atlas.factions.len() + 2
}

fn choose_goals(atlas: &mut Realms, rng: &mut Rng) {
    let year = atlas.people.year;
    for who in figures(atlas) {
        if atlas.people.lore.goal_of(who).is_some() {
            continue;
        }
        let lore = &atlas.people.lore;
        let realm = realm_of(atlas, who);
        let mut options: Vec<GoalKind> = Vec::new();
        let grudge = lore.grudges.iter().find(|g| g.holder == who);
        if let Some(g) = grudge {
            options.push(GoalKind::Avenge { target: g.against });
        }
        if let Some(r) = realm {
            let ruler = ruler_of(atlas, r);
            let heir = atlas.factions[usize::from(r)].named_heir == Some(who);
            let rival = grudge.is_some_and(|g| Some(g.against) == ruler);
            if ruler.is_some_and(|k| k != who) && (heir || rival) {
                options.push(GoalKind::GainSeat { realm: r });
            }
            if let Some(ruin) = lore.ruins.iter().find(|ruin| ruin.was == r) {
                options.push(GoalKind::Reclaim { place: ruin.place });
            }
        }
        let planned = lore
            .goals
            .iter()
            .filter(|g| g.kind == GoalKind::GreatWork)
            .count();
        if lore.artifacts.len() + planned < works_wanted(atlas) {
            options.push(GoalKind::GreatWork);
        }
        if options.is_empty() {
            continue;
        }
        let kind = options[rng.range_i32(0, options.len() as i32) as usize];
        atlas.people.lore.goals.push(Goal {
            who,
            kind,
            since: year,
        });
    }
}

// ---- wars ----

/// Realm pairs where someone holds a grudge or an oath of vengeance.
fn bitter_pairs(atlas: &Realms) -> BTreeSet<(FactionId, FactionId)> {
    let lore = &atlas.people.lore;
    let mut pairs = BTreeSet::new();
    let mut note = |a: PersonId, b: PersonId| {
        if let (Some(x), Some(y)) = (realm_of(atlas, a), realm_of(atlas, b))
            && x != y
        {
            pairs.insert((x.min(y), x.max(y)));
        }
    };
    for g in &lore.grudges {
        note(g.holder, g.against);
    }
    for g in &lore.goals {
        if let GoalKind::Avenge { target } = g.kind {
            note(g.who, target);
        }
    }
    pairs
}

/// `bitter` is a grudge or an oath between their people, `wronged` a real
/// wrong one realm did the other.
fn war_odds(rel: i8, bitter: bool, wronged: bool) -> f32 {
    let base = match rel {
        ..=-51 => 0.012,
        -50..=-11 => 0.004,
        -10..=-1 => 0.001,
        _ => 0.0,
    };
    base + if bitter { BITTER_ODDS } else { 0.0 } + if wronged { WRONG_ODDS } else { 0.0 }
}

/// Whether the realms are a warren and a realm of another folk: a war
/// between them is a hunt, and ends in no peace.
fn is_hunt(atlas: &Realms, a: FactionId, b: FactionId) -> bool {
    atlas.factions[usize::from(a)].is_warren() != atlas.factions[usize::from(b)].is_warren()
}

/// The two nearest towns of two realms, if they are within reach.
fn nearest_towns(
    atlas: &Realms,
    a: FactionId,
    b: FactionId,
) -> Option<(SettlementId, SettlementId)> {
    let towns = |f: FactionId| &atlas.factions[usize::from(f)].towns;
    let mut best: Option<(u32, SettlementId, SettlementId)> = None;
    for &p in towns(a) {
        for &q in towns(b) {
            let d = apart(
                &atlas.settlements[usize::from(p)],
                &atlas.settlements[usize::from(q)],
            );
            if d <= WAR_REACH && best.is_none_or(|(bd, ..)| d < bd) {
                best = Some((d, p, q));
            }
        }
    }
    best.map(|(_, p, q)| (p, q))
}

fn wars(atlas: &mut Realms, rng: &mut Rng, seated: &mut Vec<Succeeded>) {
    crate::grievance::prune(atlas.people, atlas.settlements, atlas.factions);
    declare_wars(atlas, rng);
    for war in atlas.people.lore.wars.clone() {
        battle(atlas, rng, war, seated);
        let years = atlas.people.year - war.since;
        if is_hunt(atlas, war.a, war.b) {
            if years >= HUNT_YEARS {
                atlas
                    .people
                    .lore
                    .wars
                    .retain(|w| (w.a, w.b) != (war.a, war.b));
            }
        } else if years >= LONGEST_WAR || (years >= 2 && rng.chance(0.3)) {
            make_peace(atlas, war);
        }
    }
    seekers_go_raiding(atlas);
}

fn declare_wars(atlas: &mut Realms, rng: &mut Rng) {
    let year = atlas.people.year;
    let bitter = bitter_pairs(atlas);
    let realms = atlas.factions.len() as FactionId;
    for a in 0..realms {
        for b in a + 1..realms {
            let hunt = is_hunt(atlas, a, b);
            let feuds = &atlas.people.feuds;
            let (by_a, by_b) = (feuds.ripe(a, b, year), feuds.ripe(b, a, year));
            let odds = if hunt {
                HUNT_ODDS
            } else {
                war_odds(
                    atlas.relations.get(a, b),
                    bitter.contains(&(a, b)),
                    by_a.is_some() || by_b.is_some(),
                )
            };
            if odds <= 0.0 || !rng.chance(odds) {
                continue;
            }
            if hunt && warren_is_spent(atlas, if is_warren_realm(atlas, a) { a } else { b }) {
                continue;
            }
            let lore = &atlas.people.lore;
            let rested = lore
                .peaces
                .iter()
                .all(|&(x, y, when)| (x, y) != (a, b) || year - when >= TRUCE);
            if lore.at_war(a) || lore.at_war(b) || !rested || nearest_towns(atlas, a, b).is_none() {
                continue;
            }
            let hunter_first = !atlas.factions[usize::from(a)].is_warren();
            let (realm, against) = match hunt {
                true if hunter_first => (a, b),
                true => (b, a),
                false => match (by_a, by_b) {
                    (Some(_), None) => (a, b),
                    (None, Some(_)) => (b, a),
                    _ if rng.chance(0.5) => (a, b),
                    _ => (b, a),
                },
            };
            let wrong = if realm == a { by_a } else { by_b };
            let why = wrong.map(|i| {
                let since = atlas.people.feuds.wrongs[i].since;
                (atlas.people.feuds.fight(i, year), since)
            });
            atlas.people.lore.wars.push(War {
                a: realm,
                b: against,
                since: year,
                battles: 0,
            });
            // A hunt nobody was wronged into needs no words.
            let what = if hunt && why.is_none() {
                Happened::WarDeclared { realm, against }
            } else {
                Happened::WarFor {
                    realm,
                    against,
                    why,
                }
            };
            atlas.people.history.push(year, what);
        }
    }
}

fn is_warren_realm(atlas: &Realms, realm: FactionId) -> bool {
    atlas.factions[usize::from(realm)].is_warren()
}

/// Whether a warren realm is down to its last few: no new hunt is raised
/// against it.
fn warren_is_spent(atlas: &Realms, realm: FactionId) -> bool {
    let adults: usize = atlas.factions[usize::from(realm)]
        .towns
        .iter()
        .map(|&t| atlas.people.adults_at(Home::Town(t)).len())
        .sum();
    adults < HUNT_SPARES
}

fn make_peace(atlas: &mut Realms, war: War) {
    let year = atlas.people.year;
    let lore = &mut atlas.people.lore;
    lore.wars.retain(|w| (w.a, w.b) != (war.a, war.b));
    lore.peaces
        .retain(|&(x, y, _)| (x, y) != (war.a.min(war.b), war.a.max(war.b)));
    lore.peaces.push((war.a.min(war.b), war.a.max(war.b), year));
    let (a, b) = (war.a, war.b);
    let settled = crate::grievance::settle(atlas.people, atlas.settlements, a, b, war.since);
    let what = match settled {
        Some((what, since, outcome)) => Happened::PeaceOver {
            a,
            b,
            what,
            since,
            outcome,
        },
        None => Happened::PeaceMade { a, b },
    };
    atlas.people.history.push(year, what);
}

/// Adults a battle leaves alive in a town, so a war never empties it.
const KEEP_ADULTS: usize = 4;

/// `n` adults of `pool` who are neither rulers nor demons, picked at random,
/// never leaving fewer than `KEEP_ADULTS` of the pool alive.
fn pick_dead(
    atlas: &Realms,
    rng: &mut Rng,
    pool: &[PersonId],
    n: usize,
    keep: usize,
) -> Vec<PersonId> {
    let mut left: Vec<PersonId> = pool
        .iter()
        .copied()
        .filter(|&p| {
            !atlas.people.get(p).demon && !is_ruler(atlas, p) && !in_colony(atlas.people, p)
        })
        .collect();
    let n = n.min(left.len().saturating_sub(keep));
    let mut out = Vec::new();
    while out.len() < n {
        out.push(left.swap_remove(rng.range_i32(0, left.len() as i32) as usize));
    }
    out
}

fn battle(atlas: &mut Realms, rng: &mut Rng, war: War, seated: &mut Vec<Succeeded>) {
    if !rng.chance(0.75) {
        return;
    }
    if is_hunt(atlas, war.a, war.b)
        && warren_is_spent(
            atlas,
            if is_warren_realm(atlas, war.a) {
                war.a
            } else {
                war.b
            },
        )
    {
        return;
    }
    let year = atlas.people.year;
    let (att_realm, def_realm) = if war.battles.is_multiple_of(2) {
        (war.a, war.b)
    } else {
        (war.b, war.a)
    };
    let from = atlas.factions[usize::from(att_realm)].towns.clone();
    if from.is_empty() {
        return;
    }
    let attacker = from[rng.range_i32(0, from.len() as i32) as usize];
    let near = |q: &SettlementId| {
        apart(
            &atlas.settlements[usize::from(attacker)],
            &atlas.settlements[usize::from(*q)],
        )
    };
    let Some(defender) = atlas.factions[usize::from(def_realm)]
        .towns
        .iter()
        .copied()
        .filter(|q| near(q) <= WAR_REACH)
        .min_by_key(|q| (near(q), *q))
    else {
        return;
    };
    if let Some(w) = atlas
        .people
        .lore
        .wars
        .iter_mut()
        .find(|w| (w.a, w.b) == (war.a, war.b))
    {
        w.battles += 1;
    }
    let att = atlas.people.adults_at(Home::Town(attacker));
    let def = atlas.people.adults_at(Home::Town(defender));
    if att.is_empty() || def.is_empty() {
        return;
    }
    let hunt = is_hunt(atlas, war.a, war.b);
    let rallied = |realm: FactionId, n: usize| {
        if hunt && !atlas.factions[usize::from(realm)].is_warren() {
            n * HUNTERS_RALLY.0 / HUNTERS_RALLY.1
        } else {
            n
        }
    };
    let hosts = seeker_hosts(atlas, att_realm, def_realm);
    let mut army_a = muster(
        Army::new(ArmyGoal::Conquer, rallied(att_realm, att.len())),
        &hosts[0],
    );
    let mut army_d = muster(
        Army::new(ArmyGoal::Conquer, rallied(def_realm, def.len())),
        &hosts[1],
    );
    let result = clash(&mut army_a, &mut army_d, rng);
    let won = result.attacker_won;
    let (losers, winners) = if won { (&def, &att) } else { (&att, &def) };
    let lost_n = (losers.len() as f32 * (0.08 + 0.1 * rng.next_f32())).ceil() as usize;
    let won_n = (winners.len() as f32 * (0.03 + 0.05 * rng.next_f32())) as usize;
    let (lost_realm, won_realm) = if won {
        (def_realm, att_realm)
    } else {
        (att_realm, def_realm)
    };
    let won_n = if hunt && !is_warren_realm(atlas, won_realm) {
        won_n / 4
    } else {
        won_n
    };
    let lost_seat =
        atlas.factions[usize::from(lost_realm)].towns[0] == if won { defender } else { attacker };
    let hunted =
        is_hunt(atlas, war.a, war.b) && atlas.factions[usize::from(lost_realm)].is_warren();
    let lost_most = if hunted { 24 } else { 12 };
    let lost_n = if hunted {
        lost_n * 2
    } else if hunt {
        lost_n.div_ceil(4)
    } else {
        lost_n
    };
    let keep = if hunted { 1 } else { KEEP_ADULTS };
    let mut dead = pick_dead(atlas, rng, losers, lost_n.clamp(1, lost_most), keep);
    let from_winners = pick_dead(atlas, rng, winners, won_n.min(6), KEEP_ADULTS);
    let lost_count = dead.len();
    dead.extend(from_winners);
    let seekers = seekers_fall(atlas, &dead, att_realm, def_realm, &hosts);
    let ruler = ruler_of(atlas, lost_realm).filter(|&r| !in_colony(atlas.people, r));
    let demon_ruler = ruler.is_some_and(|r| atlas.people.get(r).demon);
    let odds = if !demon_ruler {
        0.08
    } else if hunted && won && result.decisive {
        DEMON_SLAIN_ODDS
    } else {
        0.0
    };
    let slain = ruler.filter(|_| lost_seat && odds > 0.0 && rng.chance(odds));
    let host = |realm: FactionId| {
        ruler_of(atlas, realm).filter(|&r| !in_colony(atlas.people, r) && !dead.contains(&r))
    };
    let (att_lead, def_lead) = (host(att_realm), host(def_realm));
    mourn(atlas, &dead, lost_realm, won_realm);
    let hero = slain.filter(|&r| atlas.people.get(r).demon).and_then(|_| {
        winners.iter().copied().find(|&p| {
            !dead.contains(&p) && grown_and_alive(atlas, p) && !in_colony(atlas.people, p)
        })
    });
    for (i, &p) in dead.iter().enumerate() {
        let by = if i < lost_count {
            won_realm
        } else {
            lost_realm
        };
        atlas.people.die(p, DeathCause::Battle { by });
    }
    for &(p, enemy) in &seekers {
        sought_death(atlas, p, enemy);
    }
    if let Some(r) = slain {
        let cause = match hero {
            Some(by) => DeathCause::Slain { by: Some(by) },
            None => DeathCause::Battle { by: won_realm },
        };
        atlas.people.die(r, cause);
    }
    let named: Vec<(PersonId, bool, bool, bool)> = dead
        .iter()
        .enumerate()
        .map(|(i, &p)| (p, (i < lost_count) != won, false, false))
        .chain(att_lead.map(|r| (r, true, slain == Some(r), true)))
        .chain(def_lead.map(|r| (r, false, slain == Some(r), true)))
        .chain(hero.map(|h| (h, won, false, false)))
        .collect();
    let mut seen = Vec::new();
    for (person, attacked, fell, led) in named {
        if seen.contains(&person) {
            continue;
        }
        seen.push(person);
        let their_win = attacked == won;
        let what = Mark::Fought {
            attacker,
            defender,
            attacked,
            won: their_win,
            fell: fell || dead.contains(&person),
            led,
        };
        atlas.people.history.trace(person, year, what);
    }
    atlas.people.history.push(
        year,
        Happened::Battle {
            attacker,
            defender,
            won,
            fallen: (dead.len() + seekers.len() + usize::from(slain.is_some())) as u16,
            ruler_slain: slain,
        },
    );
    if let (Some(demon), Some(hero)) = (slain.filter(|_| demon_ruler), hero) {
        let what = Happened::HeroSlewDemon { hero, demon };
        atlas.people.history.push(year, what);
    }
    // The slain ruler fell on the losing side; `hero` slew a demon.
    let fallen: Vec<PersonId> = dead[..lost_count].iter().copied().chain(slain).collect();
    crate::lesser::loot(atlas.people, atlas.factions, &fallen, won_realm, lost_realm);
    note_the_slain(atlas, &fallen, slain, won_realm, lost_realm);
    if slain.is_some() {
        seated.extend(crate::rule::succeed(atlas.people, atlas.factions));
    }
    let decisive = result.decisive;
    let seat = atlas.factions[usize::from(def_realm)].towns[0] == defender;
    let spare = atlas.factions[usize::from(def_realm)].towns.len() > 1;
    let razed = hunted && won && !seat && spare && rng.chance(0.6);
    let sacked = won && decisive && !seat && spare && !hunt && rng.chance(0.5);
    if razed || sacked {
        ruin(atlas, rng, defender, att_realm);
    }
}

/// The dead of a battle a realm cannot forget: its ruler and the ruler's
/// kin. Its own ruler slain pays for those it mourned.
fn note_the_slain(
    atlas: &mut Realms,
    fallen: &[PersonId],
    ruler: Option<PersonId>,
    won: FactionId,
    lost: FactionId,
) {
    let year = atlas.people.year;
    if ruler.is_some() {
        atlas.people.feuds.avenge(won, lost);
    }
    let seat = atlas.factions[usize::from(lost)].ruler;
    for &who in fallen {
        // Not `family`: it reads the whole register, for every battle.
        if Some(who) == ruler || seat.is_some_and(|r| atlas.people.direct_kin(r, who)) {
            let what = Grievance::Slain { who };
            atlas.people.feuds.note(lost, Some(won), what, year);
        }
    }
}

/// A work taken from `from` wrongs the realm that lives there.
fn note_theft(atlas: &mut Realms, artifact: u16, from: SettlementId, by: PersonId) {
    let robbed = atlas.settlements[usize::from(from)].faction;
    let thieves = realm_of(atlas, by);
    let what = Grievance::Artifact { artifact };
    let year = atlas.people.year;
    atlas.people.feuds.note(robbed, thieves, what, year);
}

/// Every living person who seeks a death in battle, whatever the realm.
fn seeking(atlas: &Realms) -> Vec<PersonId> {
    let year = atlas.people.year;
    (0..atlas.people.len() as PersonId)
        .filter(|&p| {
            let who = atlas.people.get(p);
            who.alive() && who.seeks_death(year)
        })
        .collect()
}

/// The old orcs of `realm` among `seeking`: they live in one of its towns
/// and mean to die in battle; no ruler, no demon, and never the last adults
/// of a town.
fn old_orcs_of(atlas: &Realms, realm: FactionId, seeking: &[PersonId]) -> Vec<PersonId> {
    let mut roomy: BTreeMap<Home, bool> = BTreeMap::new();
    seeking
        .iter()
        .copied()
        .filter(|&p| {
            let who = atlas.people.get(p);
            who.alive()
                && realm_of(atlas, p) == Some(realm)
                && matches!(who.home, Home::Town(_))
                && !is_ruler(atlas, p)
                && !in_colony(atlas.people, p)
                && *roomy
                    .entry(who.home)
                    .or_insert_with(|| atlas.people.adults_at(who.home).len() > KEEP_ADULTS)
        })
        .collect()
}

/// The old orcs of the attacking and defending realms of a battle: they
/// join it, each as strong as several adults.
fn seeker_hosts(atlas: &Realms, att: FactionId, def: FactionId) -> [Vec<PersonId>; 2] {
    let seeking = seeking(atlas);
    [att, def].map(|realm| old_orcs_of(atlas, realm, &seeking))
}

/// `army` with the old orcs of `host` in it: each counts as several
/// fighters, for he comes very armed and means to fight to the end. They
/// can at most double the army.
fn muster(mut army: Army, host: &[PersonId]) -> Army {
    let most = usize::from(ARMY_MAX) * 2;
    let size = usize::from(army.strength) + host.len() * SEEKER_WEIGHT;
    army.strength = size.min(most) as u16;
    army
}

/// Nearly all the old orcs of the two realms in a battle fall in it; each
/// is paired with the realm it fell against.
fn seekers_fall(
    atlas: &Realms,
    dead: &[PersonId],
    att: FactionId,
    def: FactionId,
    hosts: &[Vec<PersonId>; 2],
) -> Vec<(PersonId, FactionId)> {
    let mut rng = Rng::mixed(hash(
        atlas.history_seed,
        69,
        i64::from(atlas.people.year),
        i64::from(att) << 8 | i64::from(def),
    ));
    let mut out = Vec::new();
    for (host, enemy) in hosts.iter().zip([def, att]) {
        for &p in host {
            if !dead.contains(&p) && rng.chance(SEEKER_FALLS) {
                out.push((p, enemy));
            }
        }
    }
    out
}

/// What an old orc of a realm at peace may go to die against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Quarry {
    Beast(u16),
    Warren(FactionId),
}

/// The nearest living megabeast loose on the surface within reach of a
/// town of `realm`, or warren realm not yet spent within reach of it.
fn quarry_of(atlas: &Realms, realm: FactionId) -> Option<Quarry> {
    let towns = &atlas.factions[usize::from(realm)].towns;
    let beasts = atlas
        .people
        .lore
        .beasts
        .iter()
        .enumerate()
        .filter(|(_, b)| b.slain.is_none() && b.loose())
        .filter_map(|(i, b)| {
            let near = towns
                .iter()
                .map(|&t| {
                    let s = &atlas.settlements[usize::from(t)];
                    cells_apart(b.lair, (s.x, s.y))
                })
                .min()?;
            (near <= BEAST_REACH).then_some((near, Quarry::Beast(i as u16)))
        });
    let warrens = (0..atlas.factions.len() as FactionId)
        .filter(|&f| f != realm && is_warren_realm(atlas, f))
        .filter_map(|f| {
            nearest_towns(atlas, realm, f).map(|(p, q)| (apart_of(atlas, p, q), Quarry::Warren(f)))
        });
    // Counting a warren's people is the dear part: only for the nearest.
    let mut all: Vec<(u32, Quarry)> = beasts.chain(warrens).collect();
    all.sort();
    all.into_iter()
        .map(|(_, q)| q)
        .find(|q| !matches!(*q, Quarry::Warren(f) if warren_is_spent(atlas, f)))
}

/// Old orcs of realms at peace go after a megabeast or a goblin warren
/// they can reach, and fall there. A realm at war waits for its next
/// battle, and one with nothing to fight waits too.
fn seekers_go_raiding(atlas: &mut Realms) {
    let year = atlas.people.year;
    let seeking = seeking(atlas);
    if seeking.is_empty() {
        return;
    }
    for realm in 0..atlas.factions.len() as FactionId {
        if atlas.people.lore.at_war(realm) {
            continue;
        }
        let old = old_orcs_of(atlas, realm, &seeking);
        if old.is_empty() {
            continue;
        }
        let mut rng = Rng::mixed(hash(
            atlas.history_seed,
            70,
            i64::from(year),
            i64::from(realm),
        ));
        let going: Vec<PersonId> = old
            .into_iter()
            .filter(|_| rng.chance(SEEKER_RAIDS))
            .collect();
        if going.is_empty() {
            continue;
        }
        let Some(quarry) = quarry_of(atlas, realm) else {
            continue;
        };
        for p in going {
            sought_quarry(atlas, p, quarry);
        }
    }
}

fn apart_of(atlas: &Realms, p: SettlementId, q: SettlementId) -> u32 {
    apart(
        &atlas.settlements[usize::from(p)],
        &atlas.settlements[usize::from(q)],
    )
}

/// An old orc falls in battle against the host of the realm `enemy`.
fn sought_death(atlas: &mut Realms, who: PersonId, enemy: FactionId) {
    let what = Happened::SoughtDeath {
        person: who,
        against: Some(enemy),
    };
    atlas.people.die(who, DeathCause::Battle { by: enemy });
    tell_once(atlas, what);
}

/// An old orc of a realm at peace falls in battle against a quarry.
fn sought_quarry(atlas: &mut Realms, who: PersonId, quarry: Quarry) {
    let what = match quarry {
        Quarry::Warren(warren) => {
            atlas.people.die(who, DeathCause::Battle { by: warren });
            Happened::SoughtDeath {
                person: who,
                against: Some(warren),
            }
        }
        Quarry::Beast(beast) => {
            atlas.people.die(who, DeathCause::Beast { beast });
            let kills = &mut atlas.people.lore.beasts[usize::from(beast)].kills;
            *kills = kills.saturating_add(1);
            Happened::SoughtBeast { person: who, beast }
        }
    };
    tell_once(atlas, what);
}

/// Hundreds fall this way in a history: only the first of each quarry each
/// year is told.
fn tell_once(atlas: &mut Realms, what: Happened) {
    let year = atlas.people.year;
    let target = |h: &Happened| match *h {
        Happened::SoughtDeath { against, .. } => Some((against, None)),
        Happened::SoughtBeast { beast, .. } => Some((None, Some(beast))),
        _ => None,
    };
    let told = (atlas.people.history.entries().iter().rev())
        .take_while(|e| e.year == year)
        .any(|e| target(&e.what).is_some() && target(&e.what) == target(&what));
    if !told {
        atlas.people.history.push(year, what);
    }
}

/// Kin of the first few dead hold the other realm's ruler to blame.
fn mourn(atlas: &mut Realms, dead: &[PersonId], lost_realm: FactionId, won_realm: FactionId) {
    for &p in dead.iter().take(3) {
        let enemy = if realm_of(atlas, p) == Some(lost_realm) {
            won_realm
        } else {
            lost_realm
        };
        let Some(blame) = ruler_of(atlas, enemy) else {
            continue;
        };
        let kin = atlas.people.family(p).into_iter().find(|&k| {
            k != p && !dead.contains(&k) && grown_and_alive(atlas, k) && !in_colony(atlas.people, k)
        });
        if let Some(k) = kin {
            add_grudge(atlas, k, blame, Cause::KinSlain);
        }
    }
}

/// Empties `place`, sends its people to the nearest town of their realm,
/// and shares out whatever great works it held.
fn ruin(atlas: &mut Realms, rng: &mut Rng, place: SettlementId, by: FactionId) {
    if atlas.held.contains(&place) {
        return;
    }
    let year = atlas.people.year;
    let was = atlas.settlements[usize::from(place)].faction;
    let towns = &mut atlas.factions[usize::from(was)].towns;
    towns.retain(|&t| t != place);
    let here = &atlas.settlements[usize::from(place)];
    let refuge = atlas.factions[usize::from(was)]
        .towns
        .iter()
        .copied()
        .min_by_key(|&t| (apart(here, &atlas.settlements[usize::from(t)]), t));
    let Some(refuge) = refuge else {
        atlas.factions[usize::from(was)].towns.push(place);
        return;
    };
    for id in atlas.people.living() {
        if atlas.people.get(id).home == Home::Town(place) && !in_colony(atlas.people, id) {
            let allegiance = Allegiance::Faction(was);
            atlas.people.resettle(id, Home::Town(refuge), allegiance);
        }
    }
    atlas.people.lore.ruins.push(Ruin {
        place,
        since: year,
        was,
        by,
    });
    atlas
        .people
        .history
        .push(year, Happened::Ruined { place, by });
    let town = Grievance::Town { place };
    atlas.people.feuds.note(was, Some(by), town, year);
    if let (Some(a), Some(b)) = (ruler_of(atlas, was), ruler_of(atlas, by)) {
        add_grudge(atlas, a, b, Cause::LandTaken);
    }
    let thief = ruler_of(atlas, by);
    for i in 0..atlas.people.lore.artifacts.len() {
        if atlas.people.lore.artifacts[i].holder != Holder::Place(place) {
            continue;
        }
        let artifact = i as u16;
        match thief.filter(|_| rng.chance(0.7)) {
            Some(by) => {
                atlas.people.lore.artifacts[i].holder = Holder::Person(by);
                note_theft(atlas, artifact, place, by);
                let what = Happened::ArtifactStolen {
                    artifact,
                    from: place,
                    by,
                };
                atlas.people.history.push(year, what);
            }
            None => {
                atlas.people.lore.artifacts[i].holder = Holder::Lost;
                let what = Happened::ArtifactLost {
                    artifact,
                    at: Some(place),
                };
                atlas.people.history.push(year, what);
            }
        }
    }
}

// ---- betrayal ----

fn betrayals(atlas: &mut Realms, rng: &mut Rng, seated: &mut Vec<Succeeded>) {
    let year = atlas.people.year;
    for goal in atlas.people.lore.goals.clone() {
        let GoalKind::GainSeat { realm } = goal.kind else {
            continue;
        };
        let traitor = goal.who;
        let Some(victim) = ruler_of(atlas, realm) else {
            continue;
        };
        if victim == traitor
            || atlas.people.get(victim).demon
            || !grown_and_alive(atlas, traitor)
            || is_ruler(atlas, traitor)
            || in_colony(atlas.people, traitor)
            || in_colony(atlas.people, victim)
            || realm_of(atlas, traitor) != Some(realm)
        {
            continue;
        }
        let grudge =
            (atlas.people.lore.grudges.iter()).any(|g| g.holder == traitor && g.against == victim);
        if !rng.chance(if grudge { 0.03 } else { 0.002 }) {
            continue;
        }
        // Its own stream, so the story told leaves the rest of the history be.
        let mut story = Rng::mixed(hash(
            atlas.history_seed,
            69,
            i64::from(year),
            i64::from(traitor),
        ));
        let (motive, method) = betrayal_story(atlas, &mut story, realm, traitor, victim);
        atlas
            .people
            .die(victim, DeathCause::Betrayed { by: traitor });
        atlas.people.history.push(
            year,
            Happened::Betrayal {
                realm,
                traitor,
                victim,
                motive,
                method,
            },
        );
        let faction = &mut atlas.factions[usize::from(realm)];
        crate::rule::take_seat(atlas.people, faction, realm, victim, traitor, [None; 2]);
        seated.push(Succeeded {
            faction: realm,
            old: victim,
            new: traitor,
            cause: Some(DeathCause::Betrayed { by: traitor }),
        });
    }
}

/// Years back a lost battle still weighs on a realm's ruler.
const BLAME_YEARS: i32 = 10;

/// Every motive the facts of `realm` and its two figures support, the plain
/// wish for the seat only when nothing else does.
pub(crate) fn betrayal_motives(
    atlas: &Realms,
    realm: FactionId,
    traitor: PersonId,
    victim: PersonId,
) -> Vec<Motive> {
    let year = atlas.people.year;
    let mut out = Vec::new();
    if atlas.factions[usize::from(realm)].named_heir == Some(traitor) {
        out.push(Motive::Heir);
    }
    let cause = (atlas.people.lore.grudges.iter())
        .find(|g| g.holder == traitor && g.against == victim)
        .map(|g| g.cause);
    let entries = atlas.people.history.entries();
    if cause == Some(Cause::RivalCrowned)
        && let Some(old) = entries.iter().rev().find_map(|e| match e.what {
            Happened::Succeeded {
                realm: r, old, new, ..
            } if r == realm && new == victim => Some(old),
            _ => None,
        })
    {
        out.push(Motive::PassedOver { old });
    }
    if cause == Some(Cause::KinSlain) {
        out.push(Motive::Avenging);
    }
    let own = |town: SettlementId| atlas.settlements[usize::from(town)].faction == realm;
    let lost = entries
        .iter()
        .rev()
        .take_while(|e| year - e.year <= BLAME_YEARS)
        .find_map(|e| match e.what {
            Happened::Battle {
                attacker,
                defender,
                won,
                ..
            } => match (won, own(attacker), own(defender)) {
                (false, true, _) => Some(attacker),
                (true, _, true) => Some(defender),
                _ => None,
            },
            _ => None,
        });
    if let Some(at) = lost {
        out.push(Motive::LostBattle { at });
    }
    if let Some(by) = enemy_of(atlas, realm) {
        out.push(Motive::Bribed { by });
    }
    if out.is_empty() {
        out.push(Motive::Ambition);
    }
    out
}

/// The realm `realm` is at war with, if any.
fn enemy_of(atlas: &Realms, realm: FactionId) -> Option<FactionId> {
    (atlas.people.lore.wars.iter()).find_map(|w| match (w.a == realm, w.b == realm) {
        (true, _) => Some(w.b),
        (_, true) => Some(w.a),
        _ => None,
    })
}

/// The motive and method of a betrayal, chosen from the true state.
fn betrayal_story(
    atlas: &Realms,
    rng: &mut Rng,
    realm: FactionId,
    traitor: PersonId,
    victim: PersonId,
) -> (Motive, Method) {
    let motives = betrayal_motives(atlas, realm, traitor, victim);
    let motive = motives[rng.range_i32(0, motives.len() as i32) as usize];
    let mut methods = vec![Method::Poison, Method::Knife];
    let seat = atlas.factions[usize::from(realm)].towns.first().copied();
    if let Home::Town(from) = atlas.people.get(traitor).home
        && Some(from) != seat
    {
        methods.push(Method::Revolt { from });
    }
    if enemy_of(atlas, realm).is_some() {
        methods.push(Method::Camp);
    }
    let method = methods[rng.range_i32(0, methods.len() as i32) as usize];
    (motive, method)
}

// ---- ruins ----

/// The realm that would settle `ruin` again, and the town it sends people
/// from: usually the realm that lost it, now and then its nearest
/// neighbour of the same kind of people.
fn settlers_for(
    atlas: &Realms,
    rng: &mut Rng,
    place: SettlementId,
    was: FactionId,
) -> Option<(FactionId, SettlementId)> {
    let here = &atlas.settlements[usize::from(place)];
    let goblin = here.kind.is_goblin();
    let nearest = |realm: FactionId| {
        atlas.factions[usize::from(realm)]
            .towns
            .iter()
            .copied()
            .map(|t| (apart(here, &atlas.settlements[usize::from(t)]), t))
            .min()
    };
    let mut best: Option<(u32, FactionId, SettlementId)> = None;
    for realm in 0..atlas.factions.len() as FactionId {
        let fits = atlas.factions[usize::from(realm)].is_warren() == goblin;
        let Some((d, t)) = nearest(realm).filter(|_| fits && realm != was) else {
            continue;
        };
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, realm, t));
        }
    }
    let home = nearest(was).filter(|_| !atlas.people.lore.at_war(was));
    match (home, best) {
        (Some((_, t)), _) if rng.chance(0.7) => Some((was, t)),
        (_, Some((_, realm, t))) => Some((realm, t)),
        (Some((_, t)), None) => Some((was, t)),
        _ => None,
    }
}

/// Towns with no grown person left are given up. A realm's seat is
/// settled again from its nearest town that can spare a household, and
/// otherwise stays as it is.
fn empty_towns(atlas: &mut Realms, rng: &mut Rng) {
    let year = atlas.people.year;
    let peopled: BTreeSet<SettlementId> = atlas
        .people
        .living()
        .into_iter()
        .filter(|&id| atlas.people.get(id).stage(year) >= LifeStage::Adult)
        .filter_map(|id| match atlas.people.get(id).home {
            Home::Town(t) => Some(t),
            _ => None,
        })
        .collect();
    for realm in 0..atlas.factions.len() {
        for place in atlas.factions[realm].towns.clone() {
            if peopled.contains(&place) {
                continue;
            }
            if atlas.factions[realm].towns.first() == Some(&place) {
                settle_seat(atlas, rng, realm as FactionId, place);
            } else {
                ruin(atlas, rng, place, realm as FactionId);
            }
        }
    }
}

/// Sends a household from the nearest town that has one to an empty seat.
fn settle_seat(atlas: &mut Realms, rng: &mut Rng, realm: FactionId, seat: SettlementId) {
    let here = &atlas.settlements[usize::from(seat)];
    let mut others: Vec<SettlementId> = atlas.factions[usize::from(realm)]
        .towns
        .iter()
        .copied()
        .filter(|&t| t != seat)
        .collect();
    others.sort_by_key(|&t| (apart(here, &atlas.settlements[usize::from(t)]), t));
    for from in others.into_iter().filter(|t| !atlas.held.contains(t)) {
        let Some(household) = household_to_send(atlas.factions, atlas.people, from, rng) else {
            continue;
        };
        for who in household {
            let allegiance = Allegiance::Faction(realm);
            atlas.people.resettle(who, Home::Town(seat), allegiance);
        }
        return;
    }
}

fn reclaim_ruins(atlas: &mut Realms, rng: &mut Rng) {
    empty_towns(atlas, rng);
    let year = atlas.people.year;
    for ruin in atlas.people.lore.ruins.clone() {
        if year - ruin.since < RUIN_WAIT {
            continue;
        }
        let wished = atlas.people.lore.goals.iter().any(|g| {
            g.kind == (GoalKind::Reclaim { place: ruin.place }) && grown_and_alive(atlas, g.who)
        });
        if !rng.chance(if wished { 0.12 } else { 0.04 }) {
            continue;
        }
        let Some((realm, from)) = settlers_for(atlas, rng, ruin.place, ruin.was) else {
            continue;
        };
        let near = apart(
            &atlas.settlements[usize::from(ruin.place)],
            &atlas.settlements[usize::from(from)],
        );
        if near > FOUNDING_REACH || atlas.held.contains(&from) {
            continue;
        }
        let Some(household) = household_to_send(atlas.factions, atlas.people, from, rng) else {
            continue;
        };
        for &who in &household {
            let allegiance = Allegiance::Faction(realm);
            atlas
                .people
                .resettle(who, Home::Town(ruin.place), allegiance);
        }
        atlas.settlements[usize::from(ruin.place)].faction = realm;
        atlas.factions[usize::from(realm)].towns.push(ruin.place);
        atlas.people.lore.ruins.retain(|r| r.place != ruin.place);
        atlas.people.history.push(
            year,
            Happened::Reclaimed {
                place: ruin.place,
                by: household[0],
                realm,
            },
        );
    }
}

// ---- great works ----

fn make_works(atlas: &mut Realms, rng: &mut Rng) {
    let year = atlas.people.year;
    for goal in atlas.people.lore.goals.clone() {
        if goal.kind != GoalKind::GreatWork || !grown_and_alive(atlas, goal.who) {
            continue;
        }
        let maker = goal.who;
        let Home::Town(at) = atlas.people.get(maker).home else {
            continue;
        };
        if atlas.people.lore.is_ruin(at) || !rng.chance(0.04) {
            continue;
        }
        let work = Work::ALL[rng.range_i32(0, Work::ALL.len() as i32) as usize];
        let start = rng.range_i32(0, EPITHETS.len() as i32) as usize;
        let name = (0..EPITHETS.len())
            .map(|i| format!("{} {}", EPITHETS[(start + i) % EPITHETS.len()], work.name()))
            .find(|n| atlas.people.lore.artifacts.iter().all(|a| &a.name != n));
        let Some(name) = name else { continue };
        let holder = if is_ruler(atlas, maker) {
            Holder::Person(maker)
        } else {
            Holder::Place(at)
        };
        let lore = &mut atlas.people.lore;
        lore.artifacts.push(Artifact {
            name,
            work,
            maker,
            made: year,
            holder,
        });
        lore.goals.retain(|g| g.who != maker);
        let artifact = (lore.artifacts.len() - 1) as u16;
        let what = Happened::ArtifactMade {
            artifact,
            maker,
            at,
        };
        atlas.people.history.push(year, what);
    }
}

/// A dead holder's work goes to their child, or to their town. A work
/// held by a place may be taken by someone with a grudge against its realm.
fn move_works(atlas: &mut Realms, rng: &mut Rng) {
    let year = atlas.people.year;
    for i in 0..atlas.people.lore.artifacts.len() {
        let artifact = i as u16;
        match atlas.people.lore.artifacts[i].holder {
            Holder::Person(p) if !atlas.people.get(p).alive() => {
                let child = atlas
                    .people
                    .children(p)
                    .find(|&c| atlas.people.get(c).alive());
                let home = match atlas.people.get(p).home {
                    Home::Town(t) if !atlas.people.lore.is_ruin(t) => Some(t),
                    _ => None,
                };
                let (holder, what) = match (child, home) {
                    (Some(new), _) => (
                        Holder::Person(new),
                        Happened::ArtifactPassed {
                            artifact,
                            old: p,
                            new,
                        },
                    ),
                    (None, Some(at)) => (
                        Holder::Place(at),
                        Happened::ArtifactKept {
                            artifact,
                            old: p,
                            at,
                        },
                    ),
                    (None, None) => (Holder::Lost, Happened::ArtifactLost { artifact, at: None }),
                };
                atlas.people.history.push(year, what);
                atlas.people.lore.artifacts[i].holder = holder;
            }
            Holder::Place(place) => {
                let realm = atlas.settlements[usize::from(place)].faction;
                let thief = atlas.people.lore.grudges.iter().find(|g| {
                    realm_of(atlas, g.holder).is_some_and(|r| r != realm)
                        && realm_of(atlas, g.against) == Some(realm)
                        && grown_and_alive(atlas, g.holder)
                });
                let Some(by) = thief.map(|g| g.holder) else {
                    continue;
                };
                if rng.chance(0.03) {
                    atlas.people.lore.artifacts[i].holder = Holder::Person(by);
                    note_theft(atlas, artifact, place, by);
                    let what = Happened::ArtifactStolen {
                        artifact,
                        from: place,
                        by,
                    };
                    atlas.people.history.push(year, what);
                }
            }
            _ => {}
        }
    }
}

// ---- megabeasts ----

/// A lair is at least this many regions from every settlement.
const LAIR_SPACE: u32 = 5;
/// A beast on the surface keeps this many regions from another's lair.
const ROAM_SPACE: u32 = 3;
/// A beast that wanders comes no nearer a settlement than this.
const WANDER_GAP: u32 = 2;
/// A beast will come down on a place this many regions from its lair.
pub(crate) const BEAST_REACH: u32 = 20;
/// Yearly odds that a beast of menace 10 falls on a place; low because a
/// world has dozens of them loose.
const RAVAGE_ODDS: f32 = 0.003;

/// Beasts a world holds: over two hundred, most bound in caverns.
pub(crate) fn beast_slots(atlas: &Atlas) -> u32 {
    if let Some(asked) = atlas.settings.beasts() {
        return asked;
    }
    match atlas.size {
        0..=99 => 200,
        100..=199 => 240,
        _ => 320,
    }
}

/// The first slots roam the surface (one in ten); the rest lie bound in
/// caverns, so a default world starts with 20 to 32 above ground.
pub(crate) fn surface_slots(atlas: &Atlas) -> u32 {
    beast_slots(atlas) / 10
}

/// The bound beast that breaking into cavern `layer` at `at` lets out: the
/// nearest in reach, one to a break-in so the surface stays a handful.
pub(crate) fn beast_freed_at(beasts: &[Megabeast], layer: usize, at: (u32, u32)) -> Option<u16> {
    (0..beasts.len() as u16)
        .filter_map(|i| {
            let b = &beasts[usize::from(i)];
            let apart = cells_apart(b.lair, at);
            b.freed_by(layer, apart).then_some((apart, i))
        })
        .min()
        .map(|(_, i)| i)
}

/// Regions a bound beast's lair keeps from another's.
const CAGE_SPACE: u32 = 2;
/// Yearly odds that a beast on the surface moves on to another region.
const ROAM_ODDS: f32 = 0.5;
/// The most regions a roaming beast moves in a year, along each axis.
const ROAM_STEP: i32 = 3;
/// No town breaks a beast out while this many already roam the surface.
const MOST_ROAMING: usize = 45;
/// Yearly odds that some town breaks into a cavern (about three a century).
const BREAK_IN_ODDS: f32 = 0.03;

pub(crate) fn cells_apart(a: (u32, u32), b: (u32, u32)) -> u32 {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1))
}

/// Each slot of a world holds one beast, which takes its lair in a year
/// of its own, far from towns.
fn wake_beasts(atlas: &mut Atlas) {
    let year = atlas.people.year;
    for slot in 0..beast_slots(atlas) {
        let slot_hash = hash(atlas.history_seed, 62, i64::from(slot), 0);
        if year != 5 + (slot_hash % 100) as i32 {
            continue;
        }
        let mut rng = Rng::mixed(slot_hash);
        let first = rng.range_i32(0, BeastKind::ALL.len() as i32) as usize;
        let layer = if slot < surface_slots(atlas) {
            0
        } else {
            rng.range_i32(2, 4) as u8
        };
        // A kind with no lair to be had gives way to the next, so a slot
        // wakes a beast wherever there is room for one.
        let Some((kind, lair)) = (0..BeastKind::ALL.len()).find_map(|i| {
            let kind = BeastKind::ALL[(first + i) % BeastKind::ALL.len()];
            find_lair(atlas, &mut rng, kind, layer).map(|lair| (kind, lair))
        }) else {
            continue;
        };
        let start = rng.range_i32(0, BEAST_NAMES.len() as i32) as usize;
        let taken = |n: &str| atlas.people.lore.beasts.iter().any(|b| b.name == n);
        let name = (0..BEAST_NAMES.len())
            .map(|i| BEAST_NAMES[(start + i) % BEAST_NAMES.len()])
            .find(|n| !taken(n))
            .map(str::to_owned)
            .unwrap_or_else(|| crate::names::place_avoiding(Tongue::Goblin, slot_hash, taken));
        atlas.people.lore.beasts.push(Megabeast {
            name,
            kind,
            lair,
            woke: year,
            kills: 0,
            slain: None,
            layer,
            freed: None,
        });
        let beast = (atlas.people.lore.beasts.len() - 1) as u16;
        atlas
            .people
            .history
            .push(year, Happened::BeastWoke { beast });
    }
}

fn find_lair(atlas: &Atlas, rng: &mut Rng, kind: BeastKind, layer: u8) -> Option<(u32, u32)> {
    let biomes = kind.def().lairs;
    let bound = layer > 0;
    (0..400).find_map(|_| {
        let at = (
            rng.range_i32(0, atlas.size as i32) as u32,
            rng.range_i32(0, atlas.size as i32) as u32,
        );
        let space = if bound { CAGE_SPACE } else { ROAM_SPACE };
        let biome = atlas.get(at.0, at.1).biome;
        let fits = (if bound {
            !matches!(biome, Biome::Ocean | Biome::Lake)
        } else {
            biomes.contains(&biome)
        }) && (bound
            || atlas
                .settlements
                .iter()
                .all(|s| cells_apart(at, (s.x, s.y)) >= LAIR_SPACE))
            && atlas
                .people
                .lore
                .beasts
                .iter()
                .all(|b| cells_apart(at, b.lair) >= space);
        fits.then_some(at)
    })
}

/// Beasts on the surface wander: now and then one moves a few regions, over
/// land, never onto a settlement or another beast's ground. Its own draw,
/// so the rest of history is the same whether or not they do.
fn roam_beasts(atlas: &mut Atlas) {
    let year = atlas.people.year;
    let mut rng = Rng::mixed(hash(atlas.history_seed, 67, i64::from(year), 0));
    let size = atlas.size as i32;
    for i in 0..atlas.people.lore.beasts.len() {
        let beast = &atlas.people.lore.beasts[i];
        if beast.slain.is_some() || !beast.loose() || !rng.chance(ROAM_ODDS) {
            continue;
        }
        let from = beast.lair;
        let to = (
            (from.0 as i32 + rng.range_i32(-ROAM_STEP, ROAM_STEP + 1)).clamp(0, size - 1) as u32,
            (from.1 as i32 + rng.range_i32(-ROAM_STEP, ROAM_STEP + 1)).clamp(0, size - 1) as u32,
        );
        let land = !matches!(atlas.get(to.0, to.1).biome, Biome::Ocean | Biome::Lake);
        let clear = atlas
            .settlements
            .iter()
            .all(|s| cells_apart(to, (s.x, s.y)) >= WANDER_GAP)
            && atlas.people.lore.beasts.iter().enumerate().all(|(j, b)| {
                let space = if b.loose() { ROAM_SPACE } else { CAGE_SPACE };
                j == i || cells_apart(to, b.lair) >= space
            });
        if land && clear {
            atlas.people.lore.beasts[i].lair = to;
        }
    }
}

/// Now and then a town digs down into a cavern and lets out the nearest
/// bound beast in reach, which is a deed. A town is chosen only among
/// those with something to let out, so every break-in frees a beast. Its
/// own draw, like [`dig_too_deep`].
fn break_into_caverns(atlas: &mut Atlas) {
    let year = atlas.people.year;
    let mut rng = Rng::mixed(hash(atlas.history_seed, 68, i64::from(year), 0));
    if !rng.chance(BREAK_IN_ODDS) {
        return;
    }
    let roaming = atlas
        .people
        .lore
        .beasts
        .iter()
        .filter(|b| b.loose() && b.slain.is_none())
        .count();
    if roaming >= MOST_ROAMING {
        return;
    }
    let layer = rng.range_i32(1, 3) as usize;
    let digs = |atlas: &Atlas, t: SettlementId| {
        let s = &atlas.settlements[usize::from(t)];
        beast_freed_at(&atlas.people.lore.beasts, layer, (s.x, s.y))
    };
    let sites: Vec<(SettlementId, u16)> = (0..atlas.settlements.len() as SettlementId)
        .filter(|&t| {
            atlas.settlements[usize::from(t)].kind == SettlementKind::Town
                && !atlas.people.lore.is_ruin(t)
        })
        .filter_map(|t| digs(atlas, t).map(|b| (t, b)))
        .collect();
    if sites.is_empty() {
        return;
    }
    let (place, beast) = sites[rng.range_i32(0, sites.len() as i32) as usize];
    atlas.people.lore.beasts[usize::from(beast)].freed = Some(year);
    let what = Happened::CavernBroken { place, beast };
    atlas.people.history.push(year, what);
}

/// A beast now and then falls on the nearest living place in its reach and
/// kills a few of its people, never a ruler.
fn ravage(atlas: &mut Realms, rng: &mut Rng) {
    let year = atlas.people.year;
    for i in 0..atlas.people.lore.beasts.len() {
        let beast = &atlas.people.lore.beasts[i];
        if beast.slain.is_some() || !beast.loose() {
            continue;
        }
        let (lair, menace) = (beast.lair, f32::from(beast.kind.def().menace));
        if !rng.chance(RAVAGE_ODDS * menace / 10.0) {
            continue;
        }
        let Some(place) = (0..atlas.settlements.len() as SettlementId)
            .filter(|&p| !atlas.people.lore.is_ruin(p))
            .map(|p| {
                let s = &atlas.settlements[usize::from(p)];
                (cells_apart(lair, (s.x, s.y)), p)
            })
            .filter(|&(d, _)| d <= BEAST_REACH)
            .min()
            .map(|(_, p)| p)
        else {
            continue;
        };
        let pool = atlas.people.adults_at(Home::Town(place));
        let n = rng.range_i32(1, 4) as usize;
        let dead = pick_dead(atlas, rng, &pool, n, KEEP_ADULTS);
        if dead.is_empty() {
            continue;
        }
        for &p in &dead {
            atlas.people.die(p, DeathCause::Beast { beast: i as u16 });
        }
        atlas.people.lore.beasts[i].kills += dead.len() as u16;
        let what = Happened::BeastRavaged {
            beast: i as u16,
            place,
            fallen: dead.len() as u16,
            named: dead.first().copied(),
        };
        atlas.people.history.push(year, what);
    }
}

// ---- digging too deep ----

/// Yearly odds that some town of a world digs too deep.
const DIG_TOO_DEEP_ODDS: f32 = 1.0 / 400.0;
/// Dwarves dig deepest: a dwarven town is this many times likelier.
const DWARF_DIGS: u32 = 4;
/// One in this many of a town that dug too deep dies when the dark comes up.
const DUG_DEAD_ONE_IN: usize = 5;
/// Goblins that come up with a demon king, half of them women.
const DEMON_BROOD: usize = 12;
/// Demons that come up when no king does.
pub(crate) const DEMONS_RISEN: u16 = 3;

/// Now and then a town digs too deep and the dark takes it: it becomes the
/// seat of a new warren realm, under a demon king with a brood, or with
/// three demons loose around it. Its own draw, so the rest of history is
/// the same whether or not it happens.
pub(super) fn dig_too_deep(atlas: &mut Atlas) {
    let year = atlas.people.year;
    let mut rng = Rng::mixed(hash(atlas.history_seed, 64, i64::from(year), 0));
    if !rng.chance(DIG_TOO_DEEP_ODDS) {
        return;
    }
    let seats: Vec<SettlementId> = atlas
        .factions
        .iter()
        .filter_map(|f| f.towns.first().copied())
        .collect();
    let weighted: Vec<(SettlementId, u32)> = (0..atlas.settlements.len() as SettlementId)
        .filter(|&t| {
            let s = &atlas.settlements[usize::from(t)];
            s.kind == SettlementKind::Town
                && !seats.contains(&t)
                && !atlas.people.lore.is_ruin(t)
                && atlas.factions[usize::from(s.faction)].towns.contains(&t)
        })
        .map(|t| {
            let folk = atlas.factions[usize::from(atlas.settlements[usize::from(t)].faction)].folk;
            (t, if folk == Folk::Dwarf { DWARF_DIGS } else { 1 })
        })
        .collect();
    let total: u32 = weighted.iter().map(|w| w.1).sum();
    if total == 0 {
        return;
    }
    let mut roll = rng.range_i32(0, total as i32) as u32;
    let place = weighted
        .iter()
        .find(|&&(_, w)| {
            let hit = roll < w;
            roll = roll.saturating_sub(w);
            hit
        })
        .map(|w| w.0)
        .expect("a roll under the total lands on a town");
    let king = rng.chance(0.5);
    dig_at(atlas, &mut rng, place, king);
}

/// A demon king comes up holding a work of the deep, named for him, whose
/// magic is drawn at random like any artifact's. It writes the deed.
pub(crate) fn arm_demon(
    people: &mut Register,
    history_seed: u64,
    demon: PersonId,
    at: SettlementId,
) {
    let pick = hash(history_seed, 66, i64::from(demon), 0);
    let work = Work::ALL[(pick % Work::ALL.len() as u64) as usize];
    let name = format!("{} of {}", work.name(), people.get(demon).given);
    if people.lore.artifacts.iter().any(|a| a.name == name) {
        return;
    }
    people.lore.artifacts.push(Artifact {
        name,
        work,
        maker: demon,
        made: people.year,
        holder: Holder::Person(demon),
    });
    let artifact = (people.lore.artifacts.len() - 1) as u16;
    let what = Happened::ArtifactMade {
        artifact,
        maker: demon,
        at,
    };
    people.history.push(people.year, what);
}

/// `place` digs too deep this year: with a demon king and his brood when
/// `king`, else with three demons.
pub(crate) fn dig_at(atlas: &mut Atlas, rng: &mut Rng, place: SettlementId, king: bool) {
    let year = atlas.people.year;
    let from = atlas.settlements[usize::from(place)].faction;
    let folk = atlas.factions[usize::from(from)].folk;
    let here = Home::Town(place);
    let adults = atlas.people.adults_at(here);
    let realms = Realms::of(atlas);
    let dead = pick_dead(&realms, rng, &adults, adults.len() / DUG_DEAD_ONE_IN, 0);
    for &p in &dead {
        atlas.people.die(p, DeathCause::Demons);
    }
    atlas.factions[usize::from(from)]
        .towns
        .retain(|&t| t != place);
    let at = |t: SettlementId| &atlas.settlements[usize::from(t)];
    let open = |t: SettlementId| {
        at(t).kind == SettlementKind::Town
            && !atlas.people.lore.is_ruin(t)
            && atlas.factions[usize::from(at(t).faction)]
                .towns
                .contains(&t)
    };
    let nearest = |of_folk: bool| {
        (0..atlas.settlements.len() as SettlementId)
            .filter(|&t| t != place && open(t))
            .filter(|&t| {
                let realm = at(t).faction;
                if of_folk {
                    atlas.factions[usize::from(realm)].folk == folk
                } else {
                    realm == from
                }
            })
            .min_by_key(|&t| (apart(at(place), at(t)), t))
    };
    if let Some(refuge) = nearest(true).or_else(|| nearest(false)) {
        let realm = atlas.settlements[usize::from(refuge)].faction;
        for id in atlas.people.living() {
            if atlas.people.get(id).home == here {
                atlas
                    .people
                    .resettle(id, Home::Town(refuge), Allegiance::Faction(realm));
            }
        }
    }
    let warren = atlas.relations.grow();
    for f in 0..warren {
        if !atlas.factions[usize::from(f)].is_warren() {
            atlas.relations.set(f, warren, WARREN_STANDING);
        }
    }
    let name = crate::names::realm_avoiding(
        crate::names::Tongue::Goblin,
        hash(atlas.history_seed, 65, i64::from(year), 0),
        |n| atlas.factions.iter().any(|f| f.name == n),
    );
    let ruler = atlas
        .people
        .add_demon(rng, here, Allegiance::Faction(warren));
    atlas.factions.push(Faction {
        name,
        folk: Folk::Goblin,
        towns: vec![place],
        ruler: Some(ruler),
        law: SuccessionLaw::usual(Folk::Goblin),
        named_heir: None,
    });
    let s = &mut atlas.settlements[usize::from(place)];
    s.kind = SettlementKind::Warren;
    s.faction = warren;
    let at = atlas.people.warrens.partition_point(|&w| w < place);
    atlas.people.warrens.insert(at, place);
    arm_demon(&mut atlas.people, atlas.history_seed, ruler, place);
    let first_beast = if king {
        for _ in 0..DEMON_BROOD / 2 {
            let wife = atlas.people.add_goblin(rng, here, warren, Sex::Female);
            let man = atlas.people.add_goblin(rng, here, warren, Sex::Male);
            atlas.people.pair(wife, man);
        }
        for id in atlas.people.living() {
            if atlas.people.get(id).folk == Folk::Goblin && atlas.people.is_stilled(id) {
                atlas.people.join_warren(id, here, warren);
            }
        }
        None
    } else {
        let first = atlas.people.lore.beasts.len() as u16;
        let lair = (
            atlas.settlements[usize::from(place)].x,
            atlas.settlements[usize::from(place)].y,
        );
        for _ in 0..DEMONS_RISEN {
            let taken = |n: &str| atlas.people.lore.beasts.iter().any(|b| b.name == n);
            let name = (0..8)
                .map(|_| crate::names::given(crate::names::Tongue::Demon, rng, Sex::Male, ""))
                .find(|n| !taken(n))
                .unwrap_or_else(|| format!("Nameless {}", atlas.people.lore.beasts.len()));
            atlas.people.lore.beasts.push(Megabeast {
                name,
                kind: BeastKind::Demon,
                lair,
                woke: year,
                kills: 0,
                slain: None,
                layer: 0,
                freed: None,
            });
        }
        Some(first)
    };
    atlas.people.history.push(
        year,
        Happened::DugTooDeep {
            place,
            from,
            warren,
            demon: ruler,
            first_beast,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ATLAS_SIZES;

    fn bound(lair: (u32, u32), layer: u8) -> Megabeast {
        Megabeast {
            name: "Test".to_owned(),
            kind: BeastKind::Wyrm,
            lair,
            woke: 5,
            kills: 0,
            slain: None,
            layer,
            freed: None,
        }
    }

    #[test]
    fn a_world_holds_over_two_hundred_beasts_and_twenty_to_fifty_roam() {
        for (size, total, surface) in [(65, 200, 20), (129, 240, 24), (257, 320, 32)] {
            let mut atlas = Atlas::generate_land(1, size);
            atlas.settings = crate::WorldSettings::default();
            assert_eq!(beast_slots(&atlas), total);
            assert_eq!(surface_slots(&atlas), surface);
            atlas.settings.beasts = Some(0);
            assert_eq!(beast_slots(&atlas), 0);
        }
    }

    #[test]
    fn a_break_in_frees_the_nearest_bound_beast_in_reach_and_only_one() {
        let beasts = [
            bound((20, 20), 2),
            bound((24, 20), 3),
            bound((22, 20), 2),
            bound((20, 20 + BEAST_REACH + 1), 2),
        ];
        assert_eq!(beast_freed_at(&beasts, 1, (20, 20)), Some(0));
        assert_eq!(
            beast_freed_at(&beasts, 1, (25, 20)),
            Some(2),
            "the nearer one lies too deep for this dig"
        );
        assert_eq!(beast_freed_at(&beasts, 2, (25, 20)), Some(1));
        assert_eq!(beast_freed_at(&beasts, 0, (20, 20)), None, "too shallow");
        assert_eq!(beast_freed_at(&beasts[3..], 2, (20, 20)), None, "too far");
        assert_eq!(beast_freed_at(&[], 2, (20, 20)), None);
        let mut taken = beasts.clone();
        taken[0].freed = Some(9);
        assert_eq!(beast_freed_at(&taken, 1, (20, 20)), Some(2));
    }

    #[test]
    fn towns_break_into_caverns_every_few_decades_and_free_a_beast_each_time() {
        for seed in [1, 2, 3] {
            let mut atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
            let from = atlas.people.history.len();
            let bound_before = atlas
                .people
                .lore
                .beasts
                .iter()
                .filter(|b| !b.loose())
                .count();
            for _ in 0..100 {
                atlas.people.year += 1;
                break_into_caverns(&mut atlas);
            }
            let deeds: Vec<(i32, SettlementId, u16)> = atlas.people.history.entries()[from..]
                .iter()
                .filter_map(|e| match e.what {
                    Happened::CavernBroken { place, beast } => Some((e.year, place, beast)),
                    _ => None,
                })
                .collect();
            assert!(
                (1..=8).contains(&deeds.len()),
                "{} in a century",
                deeds.len()
            );
            for &(year, place, beast) in &deeds {
                let b = &atlas.people.lore.beasts[usize::from(beast)];
                assert_eq!(b.freed, Some(year));
                assert!(b.layer > 0);
                let s = &atlas.settlements[usize::from(place)];
                assert!(cells_apart(b.lair, (s.x, s.y)) <= BEAST_REACH);
            }
            let bound_after = atlas
                .people
                .lore
                .beasts
                .iter()
                .filter(|b| !b.loose())
                .count();
            assert_eq!(bound_before - bound_after, deeds.len());
        }
    }

    #[test]
    fn no_cavern_is_broken_while_the_surface_is_crowded() {
        let mut atlas = Atlas::generate(1, ATLAS_SIZES[0]);
        let mut crowd = vec![bound((1, 1), 0); MOST_ROAMING];
        atlas.people.lore.beasts.append(&mut crowd);
        let from = atlas.people.history.len();
        for _ in 0..600 {
            atlas.people.year += 1;
            break_into_caverns(&mut atlas);
        }
        assert_eq!(atlas.people.history.len(), from);
    }

    #[test]
    fn surface_beasts_wander_over_land_a_few_regions_a_year() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let before: Vec<(u32, u32)> = atlas.people.lore.beasts.iter().map(|b| b.lair).collect();
        let mut moved = 0;
        for _ in 0..40 {
            let last: Vec<(u32, u32)> = atlas.people.lore.beasts.iter().map(|b| b.lair).collect();
            atlas.people.year += 1;
            roam_beasts(&mut atlas);
            for (i, b) in atlas.people.lore.beasts.iter().enumerate() {
                let step = cells_apart(b.lair, last[i]);
                assert!(step <= ROAM_STEP as u32);
                if b.loose() {
                    moved += usize::from(step > 0);
                    let biome = atlas.get(b.lair.0, b.lair.1).biome;
                    assert!(!matches!(biome, Biome::Ocean | Biome::Lake));
                } else {
                    assert_eq!(b.lair, before[i], "a bound beast stays in its cavern");
                }
            }
        }
        assert!(moved > 80, "{moved} moves in forty years");
    }

    /// Colony people are never a traitor or a victim, and no deed kills them.
    #[test]
    fn the_realms_deeds_never_touch_colony_people() {
        let mut ran = 0;
        for seed in [3, 4, 5] {
            let mut atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
            let rulers: Vec<PersonId> = atlas.factions.iter().filter_map(|f| f.ruler).collect();
            let mine: Vec<PersonId> = (0..atlas.people.len() as PersonId)
                .filter(|&p| {
                    let person = atlas.people.get(p);
                    person.alive()
                        && !rulers.contains(&p)
                        && matches!(person.home, Home::Town(_))
                        && p % 2 == 0
                })
                .collect();
            assert!(mine.len() > 10);
            for (i, &p) in mine.iter().enumerate() {
                if i % 2 == 0 {
                    atlas.people.set_home(p, Home::Colony);
                } else {
                    atlas
                        .people
                        .resettle(p, atlas.people.get(p).home, Allegiance::Colony);
                }
            }
            let from = atlas.people.history.len();
            for _ in 0..40 {
                atlas.people.year += 1;
                year_of_deeds(&mut atlas, Vec::new());
            }
            for e in &atlas.people.history.entries()[from..] {
                if let Happened::Betrayal {
                    traitor, victim, ..
                } = e.what
                {
                    assert!(!mine.contains(&traitor), "colony traitor, seed {seed}");
                    assert!(!mine.contains(&victim), "colony victim, seed {seed}");
                }
            }
            for &p in &mine {
                assert!(atlas.people.get(p).alive(), "deeds killed {p}, seed {seed}");
            }
            ran += atlas.people.history.len() - from;
        }
        assert!(ran > 0, "no deeds ran");
    }

    fn empty(atlas: &mut Atlas, town: SettlementId) {
        let year = atlas.people.year;
        for p in atlas.people.living() {
            let person = atlas.people.get(p);
            if person.home == Home::Town(town) && person.stage(year) >= LifeStage::Adult {
                atlas.people.end(p, crate::Gone::Died);
            }
        }
    }

    fn two_town_realm(atlas: &Atlas) -> (usize, SettlementId, SettlementId) {
        let (realm, f) = atlas
            .factions
            .iter()
            .enumerate()
            .find(|(_, f)| f.towns.len() >= 2 && !f.is_warren())
            .expect("a realm with two towns");
        (realm, f.towns[0], f.towns[1])
    }

    /// A realm of orcs, its towns, and orcs of its first town set to `age`.
    fn orc_realm(atlas: &mut Atlas, age: i32, n: usize) -> (FactionId, Vec<PersonId>) {
        let realm = (0..atlas.factions.len())
            .find(|&f| atlas.factions[f].folk == Folk::Orc)
            .expect("a realm of orcs") as FactionId;
        let town = atlas.factions[usize::from(realm)].towns[0];
        let ruler = atlas.factions[usize::from(realm)].ruler;
        let orcs: Vec<PersonId> = atlas
            .people
            .living()
            .into_iter()
            .filter(|&p| {
                let q = atlas.people.get(p);
                q.folk == Folk::Orc && q.home == Home::Town(town) && Some(p) != ruler
            })
            .take(n)
            .collect();
        for &p in &orcs {
            atlas.people.set_age(p, age);
        }
        (realm, orcs)
    }

    fn orc_world() -> Atlas {
        (1..40)
            .map(|seed| Atlas::generate(seed, ATLAS_SIZES[1]))
            .find(|a| a.factions.iter().any(|f| f.folk == Folk::Orc))
            .expect("a world with orcs")
    }

    #[test]
    fn orcs_past_nine_tenths_of_their_life_mostly_die_in_battle_and_younger_ones_do_not() {
        let (mut old, mut old_battle, mut young, mut young_battle, mut denied) = (0, 0, 0, 0, 0);
        for seed in 1..=6 {
            let atlas = Atlas::generate(seed, ATLAS_SIZES[1]);
            for id in 0..atlas.people.len() as PersonId {
                let p = atlas.people.get(id);
                let Some((year, crate::Gone::Died)) = p.gone else {
                    continue;
                };
                if p.folk != Folk::Orc {
                    continue;
                }
                let battle = matches!(
                    p.cause,
                    Some(DeathCause::Battle { .. } | DeathCause::Beast { .. })
                );
                if p.folk.seeks_death(year - p.born) {
                    old += 1;
                    old_battle += usize::from(battle);
                } else {
                    young += 1;
                    young_battle += usize::from(battle);
                }
            }
            denied += (atlas.people.history.entries().iter())
                .filter(|e| matches!(e.what, Happened::DeniedDeath { .. }))
                .count();
        }
        assert!(old > 500 && young > 500, "{old} old, {young} young");
        assert!(old_battle * 10 > old * 8, "{old_battle} of {old} old");
        assert!(young_battle * 10 < young, "{young_battle} of {young} young");
        assert!(denied > 0 && denied * 10 < old, "{denied} denied of {old}");
    }

    #[test]
    fn other_folk_die_in_battle_at_the_same_rate_at_any_age() {
        for seed in 1..=3 {
            let atlas = Atlas::generate(seed, ATLAS_SIZES[1]);
            for id in 0..atlas.people.len() as PersonId {
                let p = atlas.people.get(id);
                if let Some((year, crate::Gone::Died)) = p.gone
                    && p.folk != Folk::Orc
                    && matches!(p.cause, Some(DeathCause::Battle { .. }))
                {
                    // a man past 70 is old, but may be picked before old age takes him
                    assert!(p.folk != Folk::Men || year - p.born < 90, "{p:?}");
                }
            }
        }
    }

    #[test]
    fn only_old_orcs_of_the_realm_who_are_not_rulers_or_the_last_adults_seek_battle() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 45, 12);
        assert!(orcs.len() >= 8, "{}", orcs.len());
        let found = old_orcs(&Realms::of(&mut atlas), realm);
        for &p in &orcs {
            assert!(found.contains(&p), "{p}");
        }
        let (young, _) = (orc_realm(&mut atlas, 44, 12).1, ());
        let found = old_orcs(&Realms::of(&mut atlas), realm);
        for &p in &young {
            assert!(!found.contains(&p), "an orc of 44 is not old: {p}");
        }
        let (_, orcs) = orc_realm(&mut atlas, 45, 12);
        let ruler = atlas.factions[usize::from(realm)].ruler.expect("a ruler");
        atlas.people.set_age(ruler, 60);
        let found = old_orcs(&Realms::of(&mut atlas), realm);
        assert!(!found.contains(&ruler));
        let other = (realm + 1) % atlas.factions.len() as FactionId;
        assert!(
            old_orcs(&Realms::of(&mut atlas), other)
                .iter()
                .all(|p| !orcs.contains(p))
        );
    }

    #[test]
    fn old_men_and_goblins_do_not_seek_battle_at_ninety_percent() {
        let mut atlas = orc_world();
        let (realm, _) = orc_realm(&mut atlas, 20, 0);
        let town = atlas.factions[usize::from(realm)].towns[0];
        let folk: Vec<PersonId> = atlas
            .people
            .living()
            .into_iter()
            .filter(|&p| atlas.people.get(p).folk != Folk::Orc)
            .collect();
        for &p in &folk {
            let q = atlas.people.get(p);
            let age = q.folk.old_age() * 9 / 10 + 5;
            atlas.people.set_age(p, age);
        }
        let _ = town;
        for r in 0..atlas.factions.len() as FactionId {
            assert!(
                old_orcs(&Realms::of(&mut atlas), r)
                    .iter()
                    .all(|p| !folk.contains(p))
            );
        }
    }

    #[test]
    fn a_battle_takes_the_old_orcs_of_both_realms_and_names_the_enemy() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 47, 40);
        let enemy = (0..atlas.factions.len() as FactionId)
            .find(|&f| f != realm)
            .expect("another realm");
        let fell = fall(&mut atlas, &[], realm, enemy);
        assert!(fell.iter().all(|&(_, by)| by == enemy));
        let ours = fell.iter().filter(|(p, _)| orcs.contains(p)).count();
        assert!(ours * 10 >= orcs.len() * 7, "{ours} of {}", orcs.len());
        let again = fall(&mut atlas, &[], realm, enemy);
        assert_eq!(fell, again, "the same year gives the same fall");
        let all = fall(&mut atlas, &orcs, realm, enemy);
        assert!(
            all.iter().all(|&(p, _)| !orcs.contains(&p)),
            "the dead are not taken twice"
        );
        let theirs = fall(&mut atlas, &[], enemy, realm);
        assert!(
            theirs
                .iter()
                .all(|&(p, by)| !orcs.contains(&p) || by == enemy)
        );
    }

    #[test]
    fn who_falls_in_a_battle_is_drawn_from_which_realms_fought_it() {
        let mut atlas = orc_world();
        let (_, orcs) = orc_realm(&mut atlas, 47, 40);
        let realms = Realms::of(&mut atlas);
        let hosts = [orcs, Vec::new()];
        let fell = |att, def| -> Vec<PersonId> {
            seekers_fall(&realms, &[], att, def, &hosts)
                .into_iter()
                .map(|(p, _)| p)
                .collect()
        };
        let draws = [fell(1, 2), fell(2, 1), fell(1, 3), fell(3, 1)];
        assert_eq!(draws[0], fell(1, 2), "the same battle, the same fall");
        for (i, a) in draws.iter().enumerate() {
            for b in &draws[i + 1..] {
                assert_ne!(a, b, "another pair of realms draws another fall");
            }
        }
    }

    #[test]
    fn a_war_battle_kills_old_orcs_with_a_battle_cause_and_counts_them_fallen() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 47, 40);
        let enemy = {
            let realms = Realms::of(&mut atlas);
            (0..realms.factions.len() as FactionId)
                .find(|&f| f != realm && nearest_towns(&realms, realm, f).is_some())
                .expect("a realm in reach")
        };
        atlas.people.lore.wars.clear();
        let war = War {
            a: realm,
            b: enemy,
            since: atlas.people.year,
            battles: 0,
        };
        atlas.people.lore.wars.push(war);
        let mut dead = 0;
        for i in 0..60 {
            let mut rng = Rng::mixed(100 + i);
            let before = atlas.people.history.len();
            let gone = |a: &Atlas| a.people.living().len();
            let alive = gone(&atlas);
            super::battle(&mut Realms::of(&mut atlas), &mut rng, war, &mut Vec::new());
            if atlas.people.history.len() > before {
                let fallen = atlas
                    .people
                    .history
                    .entries()
                    .iter()
                    .rev()
                    .find_map(|e| match e.what {
                        Happened::Battle { fallen, .. } => Some(usize::from(fallen)),
                        _ => None,
                    })
                    .expect("the battle is told");
                assert_eq!(fallen, alive - gone(&atlas));
                dead = orcs
                    .iter()
                    .filter(|&&p| !atlas.people.get(p).alive())
                    .count();
                break;
            }
        }
        assert!(dead * 2 > orcs.len(), "{dead} of {}", orcs.len());
        for &p in &orcs {
            let q = atlas.people.get(p);
            if !q.alive() {
                assert!(matches!(q.cause, Some(DeathCause::Battle { .. })));
            }
        }
    }

    #[test]
    fn old_orcs_of_a_realm_at_peace_go_raiding_and_one_a_year_is_told() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 47, 40);
        atlas.people.lore.wars.clear();
        atlas.people.year += 1;
        seekers_go_raiding(&mut Realms::of(&mut atlas));
        let dead: Vec<PersonId> = orcs
            .iter()
            .copied()
            .filter(|&p| !atlas.people.get(p).alive())
            .collect();
        assert!(
            (6..=22).contains(&dead.len()),
            "{} of {}",
            dead.len(),
            orcs.len()
        );
        let quarry = quarry_of(&Realms::of(&mut atlas), realm).expect("a quarry in reach");
        for &p in &dead {
            match (atlas.people.get(p).cause, quarry) {
                (Some(DeathCause::Battle { by }), Quarry::Warren(w)) => assert_eq!(by, w),
                (Some(DeathCause::Beast { beast }), Quarry::Beast(b)) => assert_eq!(beast, b),
                (other, q) => panic!("{other:?} against {q:?}"),
            }
        }
        let year = atlas.people.year;
        let told = (atlas.people.history.entries().iter())
            .filter(|e| {
                e.year == year
                    && matches!(
                        e.what,
                        Happened::SoughtDeath { .. } | Happened::SoughtBeast { .. }
                    )
            })
            .count();
        let quarries: BTreeSet<_> = (0..atlas.people.len() as PersonId)
            .filter(|&p| matches!(atlas.people.get(p).gone, Some((y, _)) if y == year))
            .filter_map(|p| match atlas.people.get(p).cause {
                Some(DeathCause::Battle { by }) => Some((0, u32::from(by))),
                Some(DeathCause::Beast { beast }) => Some((1, u32::from(beast))),
                _ => None,
            })
            .collect();
        assert_eq!(
            told,
            quarries.len(),
            "only the first of each quarry is told"
        );
        let line = sought_line(&atlas);
        assert!(
            line.contains("old and grey, went to seek death in battle against"),
            "{line}"
        );
        assert!(line.ends_with("and found it."), "{line}");
    }

    #[test]
    fn old_orcs_of_a_realm_at_war_wait_for_the_battle_instead_of_raiding() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 47, 40);
        let enemy = (0..atlas.factions.len() as FactionId)
            .find(|&f| f != realm)
            .expect("another realm");
        let year = atlas.people.year;
        atlas.people.lore.wars.clear();
        atlas.people.lore.wars.push(War {
            a: realm,
            b: enemy,
            since: year,
            battles: 0,
        });
        seekers_go_raiding(&mut Realms::of(&mut atlas));
        assert!(orcs.iter().all(|&p| atlas.people.get(p).alive()));
    }

    #[test]
    fn a_death_sought_is_written_with_the_realm_it_was_sought_against() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 47, 3);
        let enemy = (0..atlas.factions.len() as FactionId)
            .find(|&f| f != realm)
            .expect("another realm");
        atlas.people.year += 1;
        sought_death(&mut Realms::of(&mut atlas), orcs[0], enemy);
        assert_eq!(
            atlas.people.get(orcs[0]).cause,
            Some(DeathCause::Battle { by: enemy })
        );
        let line = sought_line(&atlas);
        assert!(
            line.contains("went to seek death in battle against the host of the"),
            "{line}"
        );
        assert!(line.ends_with("and found it."), "{line}");
        let entry = (atlas.people.history.entries().iter())
            .rev()
            .find(|e| matches!(e.what, Happened::SoughtDeath { .. }))
            .expect("an entry");
        let segs = entry.sentence(&names(&atlas));
        assert!(
            segs.iter()
                .any(|g| g.link == Some(crate::Subject::Realm(enemy)))
        );
        let who = atlas.people.get(orcs[0]).name();
        assert!(line.contains(&format!("{who}, old and grey,")), "{line}");
        sought_death(&mut Realms::of(&mut atlas), orcs[1], enemy);
        assert!(!atlas.people.get(orcs[1]).alive());
        let year = atlas.people.year;
        let told = (atlas.people.history.entries().iter())
            .filter(|e| e.year == year && matches!(e.what, Happened::SoughtDeath { .. }))
            .count();
        assert_eq!(told, 1);
        let about = atlas
            .people
            .history
            .about(crate::Subject::Realm(enemy), |t| {
                atlas.settlements[usize::from(t)].faction
            });
        assert!(
            about
                .iter()
                .any(|e| matches!(e.what, Happened::SoughtDeath { .. }))
        );
    }

    fn fall(
        atlas: &mut Atlas,
        dead: &[PersonId],
        att: FactionId,
        def: FactionId,
    ) -> Vec<(PersonId, FactionId)> {
        let realms = Realms::of(atlas);
        seekers_fall(&realms, dead, att, def, &seeker_hosts(&realms, att, def))
    }

    fn bare_of_beasts(atlas: &mut Atlas) {
        for b in &mut atlas.people.lore.beasts {
            b.slain = Some(0);
        }
    }

    fn bare_of_warrens(atlas: &mut Atlas) {
        for f in 0..atlas.factions.len() {
            if atlas.factions[f].is_warren() {
                for t in atlas.factions[f].towns.clone() {
                    empty(atlas, t);
                }
            }
        }
    }

    fn lair_by(atlas: &Atlas, realm: FactionId, apart: u32) -> (u32, u32) {
        let s = &atlas.settlements[usize::from(atlas.factions[usize::from(realm)].towns[0])];
        (s.x + apart, s.y)
    }

    fn quarry(atlas: &mut Atlas, realm: FactionId) -> Option<Quarry> {
        quarry_of(&Realms::of(atlas), realm)
    }

    #[test]
    fn an_old_orc_with_nothing_to_fight_waits_and_a_beast_in_reach_is_his_quarry() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 47, 40);
        atlas.people.lore.wars.clear();
        bare_of_beasts(&mut atlas);
        bare_of_warrens(&mut atlas);
        assert_eq!(quarry(&mut atlas, realm), None);
        atlas.people.year += 1;
        seekers_go_raiding(&mut Realms::of(&mut atlas));
        assert!(orcs.iter().all(|&p| atlas.people.get(p).alive()), "waits");
        let lair = lair_by(&atlas, realm, BEAST_REACH);
        let beast = &mut atlas.people.lore.beasts[7];
        beast.lair = lair;
        beast.layer = 0;
        beast.freed = None;
        assert_eq!(beast.slain, Some(0));
        beast.slain = None;
        assert_eq!(quarry(&mut atlas, realm), Some(Quarry::Beast(7)));
        let lair = lair_by(&atlas, realm, BEAST_REACH + 1);
        atlas.people.lore.beasts[7].lair = lair;
        assert_eq!(quarry(&mut atlas, realm), None, "too far");
        let lair = lair_by(&atlas, realm, 0);
        let beast = &mut atlas.people.lore.beasts[7];
        beast.lair = lair;
        beast.layer = 2;
        assert_eq!(quarry(&mut atlas, realm), None, "bound under the ground");
        atlas.people.lore.beasts[7].freed = Some(3);
        assert_eq!(quarry(&mut atlas, realm), Some(Quarry::Beast(7)));
        atlas.people.lore.beasts[7].slain = Some(4);
        assert_eq!(quarry(&mut atlas, realm), None, "slain");
    }

    #[test]
    fn the_nearer_beast_is_the_quarry_and_old_orcs_fall_to_it_and_it_is_told() {
        let mut atlas = orc_world();
        let (realm, orcs) = orc_realm(&mut atlas, 47, 40);
        atlas.people.lore.wars.clear();
        bare_of_beasts(&mut atlas);
        for (i, apart) in [(3, 9), (5, 4), (9, 15)] {
            let lair = lair_by(&atlas, realm, apart);
            let b = &mut atlas.people.lore.beasts[i];
            b.lair = lair;
            b.layer = 0;
            b.slain = None;
        }
        assert_eq!(quarry(&mut atlas, realm), Some(Quarry::Beast(5)));
        atlas.people.year += 1;
        let before = atlas.people.lore.beasts[5].kills;
        seekers_go_raiding(&mut Realms::of(&mut atlas));
        let dead: Vec<PersonId> = orcs
            .iter()
            .copied()
            .filter(|&p| !atlas.people.get(p).alive())
            .collect();
        assert!(!dead.is_empty());
        for &p in &dead {
            assert_eq!(
                atlas.people.get(p).cause,
                Some(DeathCause::Beast { beast: 5 })
            );
        }
        let year = atlas.people.year;
        let kills: Vec<u16> = atlas.people.lore.beasts.iter().map(|b| b.kills).collect();
        assert!(usize::from(kills[5] - before) >= dead.len());
        let told: Vec<_> = (atlas.people.history.entries().iter())
            .filter(|e| e.year == year)
            .filter_map(|e| match e.what {
                Happened::SoughtBeast { person, beast } => Some((person, beast)),
                _ => None,
            })
            .collect();
        assert_eq!(told.len(), 1, "told once");
        assert_eq!(told[0].1, 5);
        let line = crate::plain(
            &(atlas.people.history.entries().iter())
                .rev()
                .find(|e| matches!(e.what, Happened::SoughtBeast { .. }))
                .expect("told")
                .sentence(&names(&atlas)),
        );
        let title = atlas.people.lore.beasts[5].title();
        assert!(
            line.contains("old and grey, went to seek death in battle against")
                && line.ends_with(&format!("{title} and found it.")),
            "{line}"
        );
        let e = (atlas.people.history.entries().iter())
            .rev()
            .find(|e| matches!(e.what, Happened::SoughtBeast { .. }))
            .expect("told");
        assert!(
            e.sentence(&names(&atlas))
                .iter()
                .any(|g| g.link == Some(crate::Subject::Beast(5)))
        );
        let about = atlas.people.history.about(crate::Subject::Beast(5), |t| {
            atlas.settlements[usize::from(t)].faction
        });
        assert!(
            about
                .iter()
                .any(|e| matches!(e.what, Happened::SoughtBeast { .. }))
        );
    }

    #[test]
    fn with_no_beast_in_reach_old_orcs_go_against_a_goblin_warren_by_name() {
        let found = (1..40).find_map(|seed| {
            let mut atlas = Atlas::generate(seed, ATLAS_SIZES[1]);
            bare_of_beasts(&mut atlas);
            let realm = (0..atlas.factions.len()).find(|&f| atlas.factions[f].folk == Folk::Orc)?
                as FactionId;
            match quarry(&mut atlas, realm) {
                Some(Quarry::Warren(w)) => Some((atlas, realm, w)),
                _ => None,
            }
        });
        let (mut atlas, realm, warren) = found.expect("an orc realm with a warren in reach");
        let (_, orcs) = orc_realm(&mut atlas, 47, 40);
        let nearest = {
            let realms = Realms::of(&mut atlas);
            (0..realms.factions.len() as FactionId)
                .filter(|&f| f != realm && is_warren_realm(&realms, f))
                .filter(|&f| !warren_is_spent(&realms, f))
                .filter_map(|f| {
                    nearest_towns(&realms, realm, f).map(|(p, q)| (apart_of(&realms, p, q), f))
                })
                .min()
                .map(|(_, f)| f)
        };
        assert_eq!(nearest, Some(warren));
        atlas.people.lore.wars.clear();
        atlas.people.year += 1;
        seekers_go_raiding(&mut Realms::of(&mut atlas));
        let dead: Vec<PersonId> = orcs
            .iter()
            .copied()
            .filter(|&p| !atlas.people.get(p).alive())
            .collect();
        assert!(!dead.is_empty());
        for &p in &dead {
            assert_eq!(
                atlas.people.get(p).cause,
                Some(DeathCause::Battle { by: warren })
            );
        }
        // Only the first death sought of each quarry a year is told.
        let line = (atlas.people.history.entries().iter())
            .rev()
            .take_while(|e| e.year == atlas.people.year)
            .find(|e| matches!(e.what, Happened::SoughtDeath { against, .. } if against == Some(warren)))
            .map(|e| crate::plain(&e.sentence(&names(&atlas))))
            .expect("a death sought");
        let name = atlas.factions[usize::from(warren)].name.clone();
        assert!(line.contains("against the host of the"), "{line}");
        assert!(line.contains(&name), "{line} names {name}");
    }

    #[test]
    fn a_warren_is_not_chosen_when_a_beast_is_nearer_and_a_spent_warren_never() {
        let mut atlas = orc_world();
        let (realm, _) = orc_realm(&mut atlas, 47, 3);
        bare_of_beasts(&mut atlas);
        let lair = lair_by(&atlas, realm, 0);
        let b = &mut atlas.people.lore.beasts[2];
        b.lair = lair;
        b.layer = 0;
        b.slain = None;
        assert_eq!(quarry(&mut atlas, realm), Some(Quarry::Beast(2)));
        bare_of_warrens(&mut atlas);
        atlas.people.lore.beasts[2].slain = Some(1);
        assert_eq!(quarry(&mut atlas, realm), None);
    }

    #[test]
    fn old_orcs_in_an_army_count_as_several_adults_and_tip_a_battle() {
        let size =
            |n, host: &[PersonId]| muster(Army::new(ArmyGoal::Conquer, n), host).strength as usize;
        assert_eq!(size(10, &[]), 10);
        assert_eq!(size(10, &[1]), 14);
        assert_eq!(size(10, &[1]), 10 + SEEKER_WEIGHT);
        assert_eq!(size(0, &[1, 2, 3]), 3 * SEEKER_WEIGHT);
        assert_eq!(size(40, &[1]), 40 + SEEKER_WEIGHT, "past the usual most");
        let most = usize::from(crate::army::ARMY_MAX) * 2;
        assert_eq!(size(40, &[7; 90]), most, "at most double");
    }

    #[test]
    fn the_old_orcs_told_of_a_beast_name_it_and_the_rest_name_a_realm() {
        let mut atlas = orc_world();
        let (realm, _) = orc_realm(&mut atlas, 47, 2);
        let person = atlas.people.living()[0];
        let beast = 3u16;
        let said = |what: Happened| {
            let e = crate::Entry { year: 1, what };
            crate::plain(&e.sentence(&names(&atlas)))
        };
        let title = atlas.people.lore.beasts[usize::from(beast)].title();
        let line = said(Happened::SoughtBeast { person, beast });
        assert!(
            line.ends_with(&format!(
                ", old and grey, went to seek death in battle against {title} and found it."
            )),
            "{line}"
        );
        let _ = realm;
    }

    fn old_orcs(atlas: &Realms, realm: FactionId) -> Vec<PersonId> {
        old_orcs_of(atlas, realm, &seeking(atlas))
    }

    fn sought_line(atlas: &Atlas) -> String {
        let e = (atlas.people.history.entries().iter())
            .rev()
            .find(|e| {
                matches!(
                    e.what,
                    Happened::SoughtDeath { .. } | Happened::SoughtBeast { .. }
                )
            })
            .expect("a death sought");
        crate::plain(&e.sentence(&names(atlas)))
    }

    #[test]
    fn the_history_says_a_death_sought_at_the_colony_and_a_death_denied() {
        let atlas = orc_world();
        let find = |sex| {
            (0..atlas.people.len() as PersonId)
                .find(|&p| atlas.people.get(p).sex == sex)
                .expect("a person of each sex")
        };
        let said = |what: Happened| {
            let e = crate::Entry { year: 1, what };
            crate::plain(&e.sentence(&names(&atlas)))
        };
        let (man, woman) = (find(crate::Sex::Male), find(crate::Sex::Female));
        let name = |p| {
            crate::plain(
                &crate::Entry {
                    year: 1,
                    what: Happened::DeniedDeath { person: p },
                }
                .sentence(&names(&atlas)),
            )
        };
        let line = said(Happened::SoughtDeath {
            person: man,
            against: None,
        });
        assert!(
            line.ends_with(
                ", old and grey, went to seek death in battle at the colony and found it."
            ),
            "{line}"
        );
        let line = said(Happened::DeniedDeath { person: man });
        assert!(
            line.ends_with(", old and grey, was denied his death in battle and died in bed."),
            "{line}"
        );
        let line = said(Happened::DeniedDeath { person: woman });
        assert!(
            line.ends_with(", old and grey, was denied her death in battle and died in bed."),
            "{line}"
        );
        assert_ne!(name(man), name(woman));
    }

    fn names(atlas: &Atlas) -> crate::Names<'_> {
        crate::Names {
            people: &atlas.people,
            settlements: &atlas.settlements,
            factions: &atlas.factions,
            first_king: atlas.first_elven_king,
            length: atlas.years,
            history_seed: atlas.history_seed,
        }
    }

    fn last_line(atlas: &Atlas) -> String {
        let e = atlas.people.history.entries().last().expect("an entry");
        crate::plain(&e.sentence(&names(atlas)))
    }

    #[test]
    fn a_town_that_digs_too_deep_becomes_a_demon_kings_warren() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (realm, _, town) = two_town_realm(&atlas);
        let folk = atlas.factions[realm].folk;
        let before = atlas.people.adults_at(Home::Town(town)).len();
        let living = atlas.people.living().len();
        let realms = atlas.factions.len();
        dig_at(&mut atlas, &mut Rng::new(7), town, true);
        let warren = realms as FactionId;
        assert_eq!(atlas.factions.len(), realms + 1);
        let f = &atlas.factions[usize::from(warren)];
        assert!(f.is_warren() && f.towns == vec![town]);
        assert!(f.name.starts_with("Warrens of "), "{}", f.name);
        let king = f.ruler.expect("a ruler");
        assert!(atlas.people.get(king).demon);
        assert!(!atlas.factions[realm].towns.contains(&town));
        let s = &atlas.settlements[usize::from(town)];
        assert_eq!((s.kind, s.faction), (SettlementKind::Warren, warren));
        assert!(atlas.people.warrens.contains(&town));
        for r in 0..realms as FactionId {
            if !atlas.factions[usize::from(r)].is_warren() {
                assert_eq!(atlas.relations.get(r, warren), WARREN_STANDING);
            }
        }
        let here = atlas.people.adults_at(Home::Town(town));
        assert!(
            here.iter()
                .all(|&p| atlas.people.get(p).folk == Folk::Goblin)
        );
        assert!(here.len() >= DEMON_BROOD, "the brood came up");
        let fled = atlas.people.living().len() + before / DUG_DEAD_ONE_IN;
        assert!(
            fled > living + DEMON_BROOD,
            "a fifth died, the rest live on"
        );
        assert!(atlas.people.living().iter().all(|&p| {
            let q = atlas.people.get(p);
            q.folk != folk || q.home != Home::Town(town)
        }));
        let line = last_line(&atlas);
        assert!(
            line.contains("dug too deep") && line.contains("rose from the dark with a brood"),
            "{line}"
        );
    }

    #[test]
    fn a_beast_woken_beside_another_never_takes_its_name() {
        let mut atlas = Atlas::generate(1, ATLAS_SIZES[0]);
        atlas.people.lore.beasts.clear();
        atlas.settings.beasts = Some(1);
        atlas.people.year = 5 + (hash(atlas.history_seed, 62, 0, 0) % 100) as i32;
        wake_beasts(&mut atlas);
        wake_beasts(&mut atlas);
        let beasts = &atlas.people.lore.beasts;
        assert_eq!(beasts.len(), 2);
        assert_ne!(beasts[0].name, beasts[1].name);
        assert!(BEAST_NAMES.contains(&beasts[1].name.as_str()));
    }

    #[test]
    fn a_town_that_digs_too_deep_without_a_king_lets_up_three_demons() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (_, _, town) = two_town_realm(&atlas);
        let beasts = atlas.people.lore.beasts.len();
        dig_at(&mut atlas, &mut Rng::new(7), town, false);
        let risen = &atlas.people.lore.beasts[beasts..];
        assert_eq!(risen.len(), usize::from(DEMONS_RISEN));
        for (i, beast) in risen.iter().enumerate() {
            assert!(!beast.name.starts_with("Nameless"), "{}", beast.name);
            let others = atlas.people.lore.beasts.iter().enumerate();
            assert!(
                others
                    .filter(|&(j, _)| j != beasts + i)
                    .all(|(_, o)| o.name != beast.name),
                "{} is named twice",
                beast.name
            );
        }
        let s = &atlas.settlements[usize::from(town)];
        assert!(
            risen
                .iter()
                .all(|b| b.kind == BeastKind::Demon && b.lair == (s.x, s.y) && b.loose())
        );
        assert!(
            !BeastKind::ALL.contains(&BeastKind::Demon),
            "demons never wake on their own"
        );
        let line = last_line(&atlas);
        assert!(line.contains("demons came up out of the dark"), "{line}");
    }

    #[test]
    fn digging_too_deep_happens_now_and_then() {
        let mut dug = 0;
        for seed in 1..=4 {
            let mut atlas = Atlas::generate(seed, ATLAS_SIZES[0]);
            for _ in 0..800 {
                atlas.people.year += 1;
                dig_too_deep(&mut atlas);
            }
            let entries = atlas.people.history.entries();
            dug += entries
                .iter()
                .filter(|e| matches!(e.what, Happened::DugTooDeep { .. }))
                .count();
        }
        assert!((1..=20).contains(&dug), "{dug} digs in 3200 years");
    }

    #[test]
    fn a_hero_who_slays_a_demon_king_is_remembered() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (_, _, town) = two_town_realm(&atlas);
        dig_at(&mut atlas, &mut Rng::new(7), town, true);
        let demon = atlas.factions.last().and_then(|f| f.ruler).expect("a king");
        let hero = atlas
            .people
            .living()
            .into_iter()
            .find(|&p| !atlas.people.get(p).demon)
            .expect("someone");
        atlas
            .people
            .history
            .push(atlas.people.year, Happened::HeroSlewDemon { hero, demon });
        let line = last_line(&atlas);
        assert!(
            line.contains("slew the demon") && line.contains("great hero"),
            "{line}"
        );
    }

    #[test]
    fn a_conquered_town_is_neither_ruined_nor_emptied_by_the_deeds() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (realm, _, town) = two_town_realm(&atlas);
        empty(&mut atlas, town);
        let mut rng = year_rng(atlas.history_seed, atlas.people.year);
        let held = [town];
        let mut realms = Realms::of(&mut atlas);
        realms.held = &held;
        empty_towns(&mut realms, &mut rng);
        ruin(&mut realms, &mut rng, town, 0);
        assert!(atlas.factions[realm].towns.contains(&town));
        assert!(!atlas.people.lore.is_ruin(town));
    }

    #[test]
    fn a_seat_is_never_refilled_from_a_conquered_town() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (realm, seat, _) = two_town_realm(&atlas);
        let others: Vec<SettlementId> = atlas.factions[realm].towns[1..].to_vec();
        empty(&mut atlas, seat);
        let there: Vec<usize> = others
            .iter()
            .map(|&t| atlas.people.living_at(Home::Town(t)))
            .collect();
        let mut rng = year_rng(atlas.history_seed, atlas.people.year);
        let mut realms = Realms::of(&mut atlas);
        realms.held = &others;
        empty_towns(&mut realms, &mut rng);
        let now: Vec<usize> = others
            .iter()
            .map(|&t| atlas.people.living_at(Home::Town(t)))
            .collect();
        assert_eq!(now, there);
        assert!(atlas.people.adults_at(Home::Town(seat)).is_empty());
    }

    #[test]
    fn an_emptied_town_that_is_not_the_seat_falls_to_ruin() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (realm, _, town) = two_town_realm(&atlas);
        empty(&mut atlas, town);
        let before = atlas.people.history.len();
        let mut rng = year_rng(atlas.history_seed, atlas.people.year);
        let mut realms = Realms::of(&mut atlas);
        empty_towns(&mut realms, &mut rng);
        assert!(!atlas.factions[realm].towns.contains(&town));
        assert!(atlas.people.lore.is_ruin(town));
        assert!(
            atlas.people.history.entries()[before..]
                .iter()
                .any(|e| matches!(e.what, Happened::Ruined { place, .. } if place == town))
        );
    }

    #[test]
    fn an_emptied_seat_is_settled_from_another_town_and_never_ruined() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (realm, seat, _) = two_town_realm(&atlas);
        empty(&mut atlas, seat);
        assert_eq!(atlas.factions[realm].towns[0], seat);
        let mut rng = year_rng(atlas.history_seed, atlas.people.year);
        let mut realms = Realms::of(&mut atlas);
        empty_towns(&mut realms, &mut rng);
        assert_eq!(atlas.factions[realm].towns[0], seat);
        assert!(!atlas.people.lore.is_ruin(seat));
    }

    #[test]
    fn a_single_town_realm_emptied_does_not_panic_or_ruin_its_seat() {
        let (mut atlas, realm, f) = (0..200)
            .find_map(|seed| {
                let atlas = Atlas::generate(seed, ATLAS_SIZES[1]);
                let (realm, f) = atlas
                    .factions
                    .iter()
                    .enumerate()
                    .find(|(_, f)| f.towns.len() == 1 && !f.is_warren())
                    .map(|(i, f)| (i, f.towns[0]))?;
                Some((atlas, realm, f))
            })
            .expect("a one-town realm");
        empty(&mut atlas, f);
        let mut rng = year_rng(atlas.history_seed, atlas.people.year);
        let mut realms = Realms::of(&mut atlas);
        empty_towns(&mut realms, &mut rng);
        assert_eq!(atlas.factions[realm].towns, vec![f]);
    }

    #[test]
    fn chaos_five_years_after_killing_a_ruler_and_a_town_is_calm_and_deterministic() {
        let run = || {
            let mut atlas = Atlas::generate(4, ATLAS_SIZES[0]);
            let (realm, _, town) = two_town_realm(&atlas);
            if let Some(r) = atlas.factions[realm].ruler {
                atlas.people.end(r, crate::Gone::Died);
            }
            empty(&mut atlas, town);
            for _ in 0..5 {
                atlas.people.year += 1;
                year_of_deeds(&mut atlas, Vec::new());
            }
            atlas
        };
        let (a, b) = (run(), run());
        assert_eq!(a.people.history.len(), b.people.history.len());
        assert_eq!(a.save_bytes(), b.save_bytes());
    }

    #[test]
    fn the_hero_who_slays_a_demon_king_is_never_a_colony_citizen_or_a_dead_man() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let (realm, _, town) = two_town_realm(&atlas);
        dig_at(&mut atlas, &mut Rng::new(7), town, true);
        let warren = (atlas.factions.len() - 1) as FactionId;
        assert!(atlas.factions[usize::from(warren)].is_warren());
        let realm = realm as FactionId;
        let lair = atlas.factions[usize::from(warren)].towns[0];
        let year = atlas.people.year;
        let others: Vec<PersonId> = atlas
            .people
            .living()
            .into_iter()
            .filter(|&p| {
                let q = atlas.people.get(p);
                matches!(q.home, Home::Town(t) if t != lair && !atlas.factions[usize::from(realm)].towns.contains(&t))
                    && q.stage(year) >= LifeStage::Adult
                    && !q.demon
            })
            .take(HUNT_SPARES / 2)
            .collect();
        for p in others {
            atlas.people.set_home(p, Home::Town(lair));
        }
        for t in atlas.factions[usize::from(realm)].towns.clone() {
            let first = atlas.people.adults_at(Home::Town(t))[0];
            atlas
                .people
                .resettle(first, Home::Town(t), Allegiance::Colony);
        }
        let war = War {
            a: realm,
            b: warren,
            since: atlas.people.year,
            battles: 0,
        };
        let mut slain = 0;
        for seed in 0..20_000 {
            if slain >= 3 {
                break;
            }
            let mut trial = atlas.clone();
            let from = trial.people.history.len();
            let mut realms = Realms::of(&mut trial);
            super::battle(&mut realms, &mut Rng::mixed(seed), war, &mut Vec::new());
            for e in &trial.people.history.entries()[from..] {
                if let Happened::HeroSlewDemon { hero, .. } = e.what {
                    slain += 1;
                    assert!(!in_colony(&trial.people, hero), "seed {seed}");
                }
            }
        }
        assert!(slain >= 3, "too few demon kings fell");
    }

    /// A realm, its ruler and a grown figure of it, in a year long after
    /// the generated history so no old battle or war counts.
    fn plotters(atlas: &mut Atlas) -> (FactionId, PersonId, PersonId) {
        let (realm, f) = atlas
            .factions
            .iter()
            .enumerate()
            .find(|(_, f)| f.towns.len() >= 2 && !f.is_warren() && f.ruler.is_some())
            .expect("a realm");
        let victim = f.ruler.unwrap();
        let realm = realm as FactionId;
        let year = atlas.people.year + 100;
        let traitor = atlas
            .people
            .living()
            .into_iter()
            .find(|&p| {
                p != victim
                    && atlas.people.get(p).home != Home::Colony
                    && atlas.people.get(p).allegiance == Allegiance::Faction(realm)
                    && atlas.people.get(p).stage(atlas.people.year) >= LifeStage::Adult
            })
            .expect("a figure");
        atlas.people.year = year;
        atlas.people.lore.wars.clear();
        atlas.people.lore.grudges.clear();
        atlas.factions[usize::from(realm)].named_heir = None;
        (realm, traitor, victim)
    }

    fn motives(atlas: &mut Atlas, f: (FactionId, PersonId, PersonId)) -> Vec<Motive> {
        betrayal_motives(&Realms::of(atlas), f.0, f.1, f.2)
    }

    fn other_town(atlas: &Atlas, realm: FactionId) -> SettlementId {
        atlas
            .settlements
            .iter()
            .position(|s| s.faction != realm)
            .expect("a foreign town") as SettlementId
    }

    fn grudge(atlas: &mut Atlas, f: (FactionId, PersonId, PersonId), cause: Cause) {
        let year = atlas.people.year;
        atlas.people.lore.grudges.push(Grudge {
            holder: f.1,
            against: f.2,
            cause,
            since: year,
        });
    }

    fn battle(
        atlas: &mut Atlas,
        ago: i32,
        attacker: SettlementId,
        defender: SettlementId,
        won: bool,
    ) {
        let year = atlas.people.year - ago;
        let what = Happened::Battle {
            attacker,
            defender,
            won,
            fallen: 3,
            ruler_slain: None,
        };
        atlas.people.history.push(year, what);
    }

    #[test]
    fn a_betrayer_with_no_cause_but_the_seat_coveted_it() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        assert_eq!(motives(&mut atlas, f), vec![Motive::Ambition]);
    }

    #[test]
    fn the_named_heir_would_not_wait() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        atlas.factions[usize::from(f.0)].named_heir = Some(f.1);
        assert_eq!(motives(&mut atlas, f), vec![Motive::Heir]);
    }

    #[test]
    fn a_rival_crowned_over_is_passed_over_only_when_the_victim_followed_someone() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        atlas.people.history = crate::History::default();
        grudge(&mut atlas, f, Cause::RivalCrowned);
        assert_eq!(motives(&mut atlas, f), vec![Motive::Ambition]);
        let (old, at) = (f.1 + 1, atlas.factions[usize::from(f.0)].towns[0]);
        let year = atlas.people.year - 5;
        let succeeded = |realm, new| Happened::Succeeded {
            realm,
            old,
            new,
            at,
            cause: None,
            beaten: [None; 2],
        };
        atlas.people.history.push(year, succeeded(f.0, f.2 + 1));
        atlas.people.history.push(year, succeeded(f.0 + 1, f.2));
        assert_eq!(motives(&mut atlas, f), vec![Motive::Ambition]);
        let mut first = succeeded(f.0, f.2);
        if let Happened::Succeeded { old, .. } = &mut first {
            *old += 1;
        }
        atlas.people.history.push(year - 20, first);
        atlas.people.history.push(year, succeeded(f.0, f.2));
        assert_eq!(motives(&mut atlas, f), vec![Motive::PassedOver { old }]);
    }

    #[test]
    fn kin_lost_in_war_avenge_but_land_taken_alone_is_not_a_motive() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        grudge(&mut atlas, f, Cause::LandTaken);
        assert_eq!(motives(&mut atlas, f), vec![Motive::Ambition]);
        atlas.people.lore.grudges.clear();
        grudge(&mut atlas, f, Cause::KinSlain);
        assert_eq!(motives(&mut atlas, f), vec![Motive::Avenging]);
        atlas.people.lore.grudges[0].against = f.1;
        assert_eq!(motives(&mut atlas, f), vec![Motive::Ambition]);
    }

    #[test]
    fn a_lost_battle_of_the_realm_within_ten_years_is_blamed_on_the_ruler() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        let (own, foe) = (
            atlas.factions[usize::from(f.0)].towns[1],
            other_town(&atlas, f.0),
        );
        battle(&mut atlas, 11, own, foe, false);
        assert_eq!(
            motives(&mut atlas, f),
            vec![Motive::Ambition],
            "too long ago"
        );
        battle(&mut atlas, 2, own, foe, true);
        battle(&mut atlas, 2, foe, own, false);
        battle(&mut atlas, 2, foe, foe, true);
        assert_eq!(
            motives(&mut atlas, f),
            vec![Motive::Ambition],
            "won, or not ours"
        );
        battle(&mut atlas, 10, own, foe, false);
        assert_eq!(motives(&mut atlas, f), vec![Motive::LostBattle { at: own }]);
        atlas.people.history = crate::History::default();
        battle(&mut atlas, 1, foe, own, true);
        assert_eq!(motives(&mut atlas, f), vec![Motive::LostBattle { at: own }]);
    }

    #[test]
    fn a_realm_at_war_may_have_a_traitor_in_the_enemys_pay() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        let (a, b) = (f.0 + 1, f.0 + 2);
        let war = |a, b| crate::lore::War {
            a,
            b,
            since: 1,
            battles: 0,
        };
        atlas.people.lore.wars.push(war(a, b));
        assert_eq!(motives(&mut atlas, f), vec![Motive::Ambition]);
        atlas.people.lore.wars.push(war(f.0, a));
        assert_eq!(motives(&mut atlas, f), vec![Motive::Bribed { by: a }]);
        atlas.people.lore.wars.clear();
        atlas.people.lore.wars.push(war(b, f.0));
        assert_eq!(motives(&mut atlas, f), vec![Motive::Bribed { by: b }]);
    }

    #[test]
    fn every_motive_the_facts_support_is_listed_together() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        atlas.factions[usize::from(f.0)].named_heir = Some(f.1);
        grudge(&mut atlas, f, Cause::KinSlain);
        atlas.people.lore.wars.push(crate::lore::War {
            a: f.0 + 1,
            b: f.0,
            since: 1,
            battles: 0,
        });
        assert_eq!(
            motives(&mut atlas, f),
            vec![
                Motive::Heir,
                Motive::Avenging,
                Motive::Bribed { by: f.0 + 1 }
            ]
        );
    }

    #[test]
    fn the_method_fits_where_the_traitor_lived_and_whether_the_realm_was_at_war() {
        let mut atlas = Atlas::generate(3, ATLAS_SIZES[0]);
        let f = plotters(&mut atlas);
        let towns = atlas.factions[usize::from(f.0)].towns.clone();
        let methods = |atlas: &mut Atlas| -> Vec<Method> {
            let realms = Realms::of(atlas);
            (0..200)
                .map(|i| {
                    let mut rng = Rng::mixed(i);
                    betrayal_story(&realms, &mut rng, f.0, f.1, f.2).1
                })
                .collect()
        };
        atlas
            .people
            .resettle(f.1, Home::Town(towns[0]), Allegiance::Faction(f.0));
        let at_seat = methods(&mut atlas);
        assert!(at_seat.contains(&Method::Poison) && at_seat.contains(&Method::Knife));
        assert!(
            at_seat
                .iter()
                .all(|m| matches!(m, Method::Poison | Method::Knife))
        );
        atlas
            .people
            .resettle(f.1, Home::Town(towns[1]), Allegiance::Faction(f.0));
        let away = methods(&mut atlas);
        assert!(away.contains(&Method::Revolt { from: towns[1] }));
        assert!(!away.contains(&Method::Camp));
        atlas.people.lore.wars.push(crate::lore::War {
            a: f.0,
            b: f.0 + 1,
            since: 1,
            battles: 0,
        });
        let war = methods(&mut atlas);
        assert!(war.contains(&Method::Camp) && war.contains(&Method::Poison));
    }

    /// Two realms of townsfolk within reach of each other.
    fn neighbours(atlas: &mut Atlas) -> (FactionId, FactionId) {
        let realms = Realms::of(atlas);
        let n = realms.factions.len() as FactionId;
        (0..n)
            .flat_map(|a| (0..n).map(move |b| (a, b)))
            .find(|&(a, b)| {
                a != b
                    && !is_hunt(&realms, a, b)
                    && !is_warren_realm(&realms, a)
                    && realms.factions[usize::from(a)].towns.len() >= 2
                    && ruler_of(&realms, a).is_some()
                    && ruler_of(&realms, b).is_some()
                    && nearest_towns(&realms, a, b).is_some()
            })
            .expect("two neighbours")
    }

    /// Runs `declare_wars` until `a` and `b` are at war, and returns the record.
    fn war_between(atlas: &mut Atlas, a: FactionId, b: FactionId) -> Happened {
        let mut rng = Rng::new(9);
        for _ in 0..5000 {
            atlas.people.lore.wars.clear();
            let from = atlas.people.history.len();
            declare_wars(&mut Realms::of(atlas), &mut rng);
            for e in &atlas.people.history.entries()[from..] {
                if let Happened::WarFor { realm, against, .. } = e.what
                    && (realm.min(against), realm.max(against)) == (a.min(b), a.max(b))
                {
                    return e.what.clone();
                }
            }
            for w in &mut atlas.people.feuds.wrongs {
                w.fought = None;
                w.wars = 0;
            }
        }
        panic!("no war");
    }

    fn words(atlas: &Atlas, what: Happened) -> String {
        let names = crate::Names {
            people: &atlas.people,
            settlements: &atlas.settlements,
            factions: &atlas.factions,
            first_king: None,
            length: 0,
            history_seed: 0,
        };
        let entry = crate::Entry {
            year: atlas.people.year,
            what,
        };
        crate::plain(&entry.sentence(&names))
    }

    #[test]
    fn a_wrong_makes_war_likelier() {
        for rel in [-80, -30, -5, 20] {
            assert!(war_odds(rel, false, true) > war_odds(rel, false, false));
        }
    }

    #[test]
    fn a_ruined_town_goes_from_deed_to_war_to_peace() {
        let mut atlas = Atlas::generate(5, ATLAS_SIZES[0]);
        let (a, b) = neighbours(&mut atlas);
        atlas.people.feuds = Default::default();
        atlas.people.lore.peaces.clear();
        let town = atlas.factions[usize::from(a)].towns[1];
        let name = atlas.settlements[usize::from(town)].name.clone();
        let year = atlas.people.year;
        ruin(&mut Realms::of(&mut atlas), &mut Rng::new(1), town, b);

        let war = war_between(&mut atlas, a, b);
        let what = Grievance::Town { place: town };
        assert_eq!(
            war,
            Happened::WarFor {
                realm: a,
                against: b,
                why: Some((what, year))
            }
        );
        assert!(war.subjects().contains(&crate::Subject::Place(town)));
        let said = words(&atlas, war.clone());
        assert!(
            said.ends_with(&format!("over the loss of {name} in year {year}.")),
            "{said}"
        );

        let since = atlas.people.year;
        make_peace(
            &mut Realms::of(&mut atlas),
            War {
                a,
                b,
                since,
                battles: 0,
            },
        );
        let peace = atlas
            .people
            .history
            .entries()
            .last()
            .expect("a record")
            .what
            .clone();
        assert!(words(&atlas, peace).ends_with(&format!("made peace; {name} was not given back.")));
        assert_eq!(atlas.people.feuds.wrongs.len(), 1, "it may be fought again");
    }

    #[test]
    fn a_work_won_back_is_settled_and_no_reason_again() {
        let mut atlas = Atlas::generate(5, ATLAS_SIZES[0]);
        let (a, b) = neighbours(&mut atlas);
        atlas.people.feuds = Default::default();
        atlas.people.lore.peaces.clear();
        let (ours, theirs) = (
            atlas.factions[usize::from(a)].ruler.expect("a ruler"),
            atlas.factions[usize::from(b)].ruler.expect("a ruler"),
        );
        let home = atlas.factions[usize::from(a)].towns[0];
        atlas.people.lore.artifacts.push(Artifact {
            name: "Pale Cup".to_string(),
            work: Work::Cup,
            maker: ours,
            made: 0,
            holder: Holder::Person(theirs),
        });
        let artifact = atlas.people.lore.artifacts.len() as u16 - 1;
        note_theft(&mut Realms::of(&mut atlas), artifact, home, theirs);
        let war = war_between(&mut atlas, a, b);
        assert!(words(&atlas, war).contains("over Pale Cup, stolen in year "));

        atlas.people.lore.artifacts[usize::from(artifact)].holder = Holder::Person(ours);
        let since = atlas.people.year;
        make_peace(
            &mut Realms::of(&mut atlas),
            War {
                a,
                b,
                since,
                battles: 0,
            },
        );
        let peace = atlas
            .people
            .history
            .entries()
            .last()
            .expect("a record")
            .what
            .clone();
        let said = words(&atlas, peace);
        assert!(said.contains("Pale Cup is back with the "), "{said}");
        assert!(atlas.people.feuds.wrongs.is_empty());
    }

    #[test]
    fn a_war_with_no_wrong_says_so_and_a_slain_ruler_is_one() {
        let mut atlas = Atlas::generate(5, ATLAS_SIZES[0]);
        let (a, b) = neighbours(&mut atlas);
        atlas.people.feuds = Default::default();
        atlas.people.lore.peaces.clear();
        atlas.relations.set(a, b, -80);
        let war = war_between(&mut atlas, a, b);
        assert!(words(&atlas, war).ends_with("out of bad blood, with no wrong to name."));

        let ruler = atlas.factions[usize::from(a)].ruler.expect("a ruler");
        note_the_slain(&mut Realms::of(&mut atlas), &[ruler], Some(ruler), b, a);
        let slain = Grievance::Slain { who: ruler };
        assert_eq!(atlas.people.feuds.wrongs[0].what, slain);
        assert_eq!(atlas.people.feuds.wrongs[0].to, a);
    }
}
