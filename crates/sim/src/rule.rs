//! Succession: when a faction's ruler is dead the heir takes the seat the
//! same day, by the faction's law (see 15, Rulers). Worldgen runs it every
//! year of history and play every day, so both write the same record.

use crate::history::Happened;
use crate::people::{Allegiance, Home, PersonId, Register};
use crate::settlement::{Faction, FactionId, SuccessionLaw};

/// A ruler who took over today.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Succeeded {
    pub faction: FactionId,
    pub old: PersonId,
    pub new: PersonId,
}

/// Seats the heir of every faction whose ruler is no longer living, and
/// writes it in the history. A faction with no heir keeps looking.
pub(crate) fn succeed(people: &mut Register, factions: &mut [Faction]) -> Vec<Succeeded> {
    let mut done = Vec::new();
    let mut ruling: Vec<PersonId> = factions.iter().filter_map(|f| f.ruler).collect();
    for (f, faction) in factions.iter_mut().enumerate() {
        let Some(old) = faction.ruler.filter(|&r| (r as usize) < people.len()) else {
            continue;
        };
        let Some(&seat) = faction.towns.first() else {
            note_ring_lost(people, f as FactionId, old);
            continue;
        };
        if !people.get(old).alive() {
            let faction_id = f as FactionId;
            let Some(new) = people.heir_not(
                faction.law,
                old,
                faction_id,
                seat,
                faction.named_heir,
                &ruling,
            ) else {
                note_ring_lost(people, faction_id, old);
                continue;
            };
            take_seat(people, faction, faction_id, old, new);
            ruling.push(new);
            done.push(Succeeded {
                faction: faction_id,
                old,
                new,
            });
        }
        name_heir(people, faction);
    }
    done
}

/// A dead ruler who held The One left no heir: write it once. The ring
/// stays on `people.ring` as the last holder and goes on with the next
/// ruler the realm seats.
fn note_ring_lost(people: &mut Register, realm: FactionId, old: PersonId) {
    if people.ring != Some(old) || people.ring_lost || people.get(old).alive() {
        return;
    }
    people.ring_lost = true;
    let year = people.year;
    people.history.push(year, Happened::RingLost { realm, old });
}

/// `new` takes the seat of `faction` from `old`: an heir living in another
/// town of the realm comes to the seat, and The One goes with it.
pub(crate) fn take_seat(
    people: &mut Register,
    faction: &mut Faction,
    faction_id: FactionId,
    old: PersonId,
    new: PersonId,
) {
    let seat = faction.towns[0];
    faction.ruler = Some(new);
    faction.named_heir = None;
    if let Home::Town(town) = people.get(new).home
        && town != seat
    {
        people.resettle(new, Home::Town(seat), Allegiance::Faction(faction_id));
    }
    let year = people.year;
    people.history.push(
        year,
        Happened::Succeeded {
            realm: faction_id,
            old,
            new,
            at: seat,
        },
    );
    if people.ring == Some(old) {
        people.ring = Some(new);
        people.ring_lost = false;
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
