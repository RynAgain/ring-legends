//! Tombs. When an adult citizen dies, the body goes to the nearest free
//! tile of a Tomb zone on its level, and the tile keeps the name. Nobody
//! carries the body there; the grave simply takes the tile where the
//! zone has room. Those who loved the dead grieve less when there is a
//! grave, and a post holder's burial is written in the colony's history.

use super::{CitizenId, World, ZoneKind};
use crate::{Happened, PersonId, Pos};

impl World {
    /// Who lies at `p`, if it is a grave.
    pub fn buried_at(&self, p: Pos) -> Option<PersonId> {
        self.tombs.get(&p).copied()
    }

    /// Whether `person` has a grave.
    pub(super) fn has_grave(&self, person: PersonId) -> bool {
        self.tombs.values().any(|&who| who == person)
    }

    /// Lays `person`, who died at `at`, in the nearest free tomb tile.
    pub(super) fn bury(&mut self, cid: CitizenId, person: PersonId, at: Pos) {
        let with_kin = self.buries_with_kin();
        let spot = self
            .zones
            .iter()
            .filter(|(_, z)| z.kind == ZoneKind::Tomb)
            .flat_map(|(id, z)| {
                let kin = with_kin && self.tomb_has_kin(id, person);
                z.area.positions().map(move |p| (!kin, p))
            })
            .filter(|(_, p)| p.z == at.z && !self.tombs.contains_key(p) && self.map.walkable(*p))
            .min_by_key(|(far, p)| (*far, (p.x - at.x).abs() + (p.y - at.y).abs(), *p))
            .map(|(_, p)| p);
        let Some(spot) = spot else {
            return;
        };
        self.tombs.insert(spot, person);
        if self.post_of(cid).is_some() {
            self.chronicle(Happened::ColonyBurial { person });
        }
    }
}
