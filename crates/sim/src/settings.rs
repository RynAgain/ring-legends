//! World settings: the counts a new world is made with. Every field left
//! `None` takes the number worldgen has always chosen, so a default world
//! is the same world as before (see 02).

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct WorldSettings {
    /// Goblin warrens standing at year 0; `None` follows the high ground.
    pub warrens: Option<u8>,
    /// Volcanoes; `None` is one and one more for each 100 regions of width.
    pub volcanoes: Option<u8>,
    /// Megabeasts the world holds, bound and loose; `None` follows its size.
    pub beasts: Option<u8>,
    /// Living goblins a warren holds before its births slow to nothing;
    /// `None` is as many as a town.
    pub warren_room: Option<u16>,
}

/// Most warrens, volcanoes and beasts a world may be asked for. Beasts are
/// bounded by the names there are for them.
pub const MOST_WARRENS: u8 = 24;
pub const MOST_VOLCANOES: u8 = 16;
pub const MOST_BEASTS: u8 = 12;

/// The choices the new world screen offers, besides the default.
pub const WARREN_CHOICES: [u8; 5] = [1, 3, 6, 12, 24];
pub const VOLCANO_CHOICES: [u8; 4] = [1, 2, 4, 8];
pub const BEAST_CHOICES: [u8; 5] = [0, 2, 4, 8, 12];
pub const WARREN_ROOM_CHOICES: [u16; 4] = [25, 50, 150, 300];

impl WorldSettings {
    pub fn warrens(self) -> Option<usize> {
        self.warrens.map(|n| usize::from(n.clamp(1, MOST_WARRENS)))
    }

    pub fn volcanoes(self) -> Option<usize> {
        self.volcanoes
            .map(|n| usize::from(n.clamp(1, MOST_VOLCANOES)))
    }

    pub fn beasts(self) -> Option<u32> {
        self.beasts.map(|n| u32::from(n.min(MOST_BEASTS)))
    }

    pub fn warren_room(self) -> Option<usize> {
        self.warren_room.map(|n| usize::from(n.max(1)))
    }
}
