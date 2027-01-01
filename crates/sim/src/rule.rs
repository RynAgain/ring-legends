//! Succession: when a faction's ruler is dead the heir takes the seat the
//! same day, by the faction's law (see 15, Rulers). Worldgen runs it every
//! year of history and play every day, so both write the same record.

use crate::history::Happened;
use crate::people::{Allegiance, DeathCause, Folk, Home, PersonId, Register};
use crate::settlement::{Faction, FactionId, SettlementId, SuccessionLaw};

/// A ruler who took over today.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Succeeded {
    pub faction: FactionId,
    pub old: PersonId,
    pub new: PersonId,
    pub cause: Option<DeathCause>,
}

/// Seats the heir of every faction whose ruler is no longer living, and
/// writes it in the history. A faction with no heir keeps looking.
pub(crate) fn succeed(people: &mut Register, factions: &mut [Faction]) -> Vec<Succeeded> {
    succeed_at(people, factions, None)
}

/// [`succeed`] with the colony as the seat of the realm `capital`, where
/// kin born there may be the heir too.
pub(crate) fn succeed_at(
    people: &mut Register,
    factions: &mut [Faction],
    capital: Option<FactionId>,
) -> Vec<Succeeded> {
    let mut done = Vec::new();
    let mut ruling: Vec<PersonId> = factions.iter().filter_map(|f| f.ruler).collect();
    for (f, faction) in factions.iter_mut().enumerate() {
        let Some(old) = faction.ruler.filter(|&r| (r as usize) < people.len()) else {
            continue;
        };
        let Some(&seat) = faction.towns.first() else {
            note_ring_lost(people, f as FactionId, old, None);
            continue;
        };
        let faction_id = f as FactionId;
        let challenged = challenges(faction)
            && !people.get(old).demon
            && people.get(old).seeks_death(people.year);
        if challenged && people.get(old).alive() {
            // An old orc ruler gives up the seat to whoever wins it.
            if let Some((new, beaten)) = people.challenge(seat, old, &ruling) {
                take_seat(people, faction, faction_id, old, new, beaten);
                ruling.retain(|&r| r != old);
                ruling.push(new);
                done.push(Succeeded {
                    faction: faction_id,
                    old,
                    new,
                    cause: None,
                });
            }
        } else if !people.get(old).alive() {
            let (new, beaten) = match challenges(faction)
                .then(|| people.challenge(seat, old, &ruling))
                .flatten()
            {
                Some(won) => won,
                None => {
                    let Some(new) = people.heir_not(
                        faction.law,
                        old,
                        faction_id,
                        seat,
                        faction.named_heir,
                        &ruling,
                        capital == Some(faction_id),
                    ) else {
                        note_ring_lost(people, faction_id, old, Some(seat));
                        continue;
                    };
                    (new, [None; 2])
                }
            };
            take_seat(people, faction, faction_id, old, new, beaten);
            ruling.push(new);
            done.push(Succeeded {
                faction: faction_id,
                old,
                new,
                cause: people.get(old).cause,
            });
        }
        name_heir(people, faction);
    }
    done
}

/// Whether the seat of `faction` goes to the winner of a challenge: orcs
/// follow the strongest, and the strongest is whoever wins it (see 15).
fn challenges(faction: &Faction) -> bool {
    faction.folk == Folk::Orc && faction.law == SuccessionLaw::Strongest
}

/// A dead ruler who held the First Star left no heir: write it once. The ring
/// stays on `people.ring` as the last holder and goes on with the next
/// ruler the realm seats.
fn note_ring_lost(
    people: &mut Register,
    realm: FactionId,
    old: PersonId,
    seat: Option<SettlementId>,
) {
    if people.ring != Some(old) || people.ring_lost || people.get(old).alive() {
        return;
    }
    people.ring_lost = true;
    let year = people.year;
    people.history.push(year, Happened::RingLost { realm, old });
    let fell = match people.get(old).home {
        Home::Town(town) => Some(town),
        _ => seat,
    };
    people.ring_at = fell;
    if let Some(at) = fell {
        people.history.push(year, Happened::RingFell { old, at });
    }
}

/// Chance in a hundred, each year, that the realm nearest a fallen ring
/// gets to it before it is lost to sight again.
const SCRAMBLE_PERCENT: u64 = 60;
const SCRAMBLE_SALT: u64 = 0x7f4a_7c15_9e37_79b9;
/// A realm reaches for a fallen ring within this share of the map.
const SCRAMBLE_REACH_DIV: u32 = 5;

/// The ring lies where its holder fell. Some years the nearest realm with
/// a living ruler, near enough to hear of it, takes it up for the ruler;
/// otherwise it goes on lying there for the colony or a thief to find.
pub(crate) fn scramble_ring(
    people: &mut Register,
    factions: &[Faction],
    settlements: &[crate::settlement::Settlement],
) {
    let Some(at) = people.ring_at.filter(|_| people.ring_lost) else {
        return;
    };
    let mut rng = crate::Rng::mixed(people.seed ^ SCRAMBLE_SALT ^ people.year as u64);
    if rng.next_u64() % 100 >= SCRAMBLE_PERCENT {
        return;
    }
    let Some(spot) = settlements.get(usize::from(at)) else {
        return;
    };
    let extent = settlements.iter().map(|s| s.x.max(s.y)).max().unwrap_or(0);
    let reach = i64::from(extent / SCRAMBLE_REACH_DIV);
    let away = |t: SettlementId| -> i64 {
        let s = &settlements[usize::from(t)];
        let (dx, dy) = (
            i64::from(s.x) - i64::from(spot.x),
            i64::from(s.y) - i64::from(spot.y),
        );
        dx * dx + dy * dy
    };
    let winner = factions
        .iter()
        .enumerate()
        .filter_map(|(f, faction)| {
            let ruler = faction
                .ruler
                .filter(|&r| people.get(r).alive() && !people.get(r).demon)?;
            let near = faction.towns.iter().map(|&t| away(t)).min()?;
            (near <= reach * reach).then_some((near, f as FactionId, ruler))
        })
        .min();
    let Some((_, realm, by)) = winner else {
        return;
    };
    people.ring = Some(by);
    people.ring_lost = false;
    people.ring_at = None;
    let year = people.year;
    people
        .history
        .push(year, Happened::RingSeized { realm, by, at });
}

/// `new` takes the seat of `faction` from `old`: an heir living in another
/// town of the realm comes to the seat with their partner, and the First Star goes
/// with it.
pub(crate) fn take_seat(
    people: &mut Register,
    faction: &mut Faction,
    faction_id: FactionId,
    old: PersonId,
    new: PersonId,
    beaten: [Option<PersonId>; 2],
) {
    let seat = faction.towns[0];
    faction.ruler = Some(new);
    faction.named_heir = None;
    if let Home::Town(town) = people.get(new).home
        && town != seat
    {
        let partner =
            (people.get(new).partner).filter(|&q| matches!(people.get(q).home, Home::Town(_)));
        for who in [Some(new), partner].into_iter().flatten() {
            people.resettle(who, Home::Town(seat), Allegiance::Faction(faction_id));
        }
    }
    let year = people.year;
    people.history.push(
        year,
        Happened::Succeeded {
            realm: faction_id,
            old,
            new,
            at: seat,
            cause: people.get(old).cause,
            beaten,
        },
    );
    if people.ring == Some(old) {
        people.ring = Some(new);
        people.ring_lost = false;
        people.ring_at = None;
        people.history.push(
            year,
            Happened::RingPassed {
                realm: faction_id,
                old,
                new,
            },
        );
    }
}

/// A named-heir ruler names an heir on taking power, and another the
/// same day if the heir dies.
fn name_heir(people: &Register, faction: &mut Faction) {
    let Some(ruler) = faction.ruler else { return };
    if faction.law != SuccessionLaw::NamedHeir
        || faction.named_heir.is_some_and(|h| people.get(h).alive())
    {
        return;
    }
    faction.named_heir = people.most_skilled(faction.towns[0], ruler);
}

/// The living rulers of `factions`.
pub(crate) fn rulers(factions: &[Faction]) -> Vec<PersonId> {
    factions.iter().filter_map(|f| f.ruler).collect()
}
