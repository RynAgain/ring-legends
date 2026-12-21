//! Realm borders: each region within reach of a realm's places belongs to
//! the realm of the nearest one. A town's reach grows with its people, a
//! ruined place's land goes to whoever ruined it (see 14).

use crate::{Atlas, FactionId, Home, SettlementId, SettlementKind};

/// A place's reach in regions with no one in it; each `PEOPLE_PER_REACH`
/// adults add one, up to `MOST_GROWN`.
const TOWN_REACH: u32 = 3;
const WARREN_REACH: u32 = 2;
const CAMP_REACH: u32 = 1;
const PEOPLE_PER_REACH: usize = 10;
const MOST_GROWN: u32 = 5;
/// How far a ruined place's land stays with whoever ruined it.
const RUIN_REACH: u32 = 2;

/// How far from `place` its realm's land runs.
fn reach(atlas: &Atlas, place: SettlementId) -> u32 {
    let grown = (atlas.people.adults_at(Home::Town(place)).len() / PEOPLE_PER_REACH) as u32;
    match atlas.settlements[usize::from(place)].kind {
        SettlementKind::Town => TOWN_REACH + grown.min(MOST_GROWN),
        SettlementKind::Warren => WARREN_REACH + grown.min(MOST_GROWN / 2),
        SettlementKind::Camp => CAMP_REACH,
    }
}

/// Who owns each region, row by row (`y * size + x`): the realm of the
/// nearest place whose reach covers it, the lowest place on a tie.
pub fn claim(atlas: &Atlas) -> Vec<Option<FactionId>> {
    let size = atlas.size as usize;
    let mut best: Vec<Option<(u32, SettlementId, FactionId)>> = vec![None; size * size];
    let mut hold = |place: SettlementId, owner: FactionId, reach: u32| {
        let s = &atlas.settlements[usize::from(place)];
        let (x, y) = (i64::from(s.x), i64::from(s.y));
        let r = i64::from(reach);
        for cy in (y - r).max(0)..=(y + r).min(size as i64 - 1) {
            for cx in (x - r).max(0)..=(x + r).min(size as i64 - 1) {
                let apart = (cx - x).abs().max((cy - y).abs()) as u32;
                let slot = &mut best[cy as usize * size + cx as usize];
                if slot.is_none_or(|(d, p, _)| (apart, place) < (d, p)) {
                    *slot = Some((apart, place, owner));
                }
            }
        }
    };
    for (f, faction) in atlas.factions.iter().enumerate() {
        for &place in &faction.towns {
            hold(place, f as FactionId, reach(atlas, place));
        }
    }
    for ruin in &atlas.people.lore.ruins {
        let held = atlas.factions.iter().any(|f| f.towns.contains(&ruin.place));
        if !held && usize::from(ruin.by) < atlas.factions.len() {
            hold(ruin.place, ruin.by, RUIN_REACH);
        }
    }
    best.into_iter().map(|b| b.map(|(_, _, f)| f)).collect()
}

impl Atlas {
    /// Redraws the borders from where the realms stand now.
    pub fn claim_territory(&mut self) {
        self.territory = claim(self);
    }

    /// The realm that holds the region at `(x, y)`, if any.
    pub fn owner_at(&self, x: u32, y: u32) -> Option<FactionId> {
        self.territory
            .get((y * self.size + x) as usize)
            .copied()
            .flatten()
    }

    /// How many regions `realm` holds.
    pub fn land_of(&self, realm: FactionId) -> usize {
        self.territory.iter().filter(|&&o| o == Some(realm)).count()
    }
}
