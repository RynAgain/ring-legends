//! Word of the colony spreading to towns and warrens by distance (see 14).
//! What a settlement knows is kept on the colony's [`WorldMap`], where the
//! raids step reads it.

use super::World;

impl World {
    /// Once a day, lets word of the colony travel. It goes by the wealth
    /// written down at the last season turn, so it costs nothing to reckon.
    pub(super) fn spread_word(&mut self) {
        if self.lost || self.citizens.is_empty() {
            return;
        }
        let wealth = self.wealth_log.last().copied().unwrap_or(0);
        self.world_map.spread_word(self.tick, wealth);
    }
}
