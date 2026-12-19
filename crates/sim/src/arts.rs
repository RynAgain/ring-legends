//! The dances, poems and music of each people, made with the world (see
//! 10, Taverns, performances, dance and poetry forms).

use crate::atlas::hash;
use crate::people::Register;
use crate::{Folk, ItemKind, Rng};

/// Peoples with art forms of their own. Wildblood share the men's.
const ARTISTS: [Folk; 5] = [Folk::Men, Folk::Dwarf, Folk::Elf, Folk::Orc, Folk::Goblin];

const EPITHETS: [&str; 10] = [
    "Ember",
    "Long",
    "Hollow",
    "Silver",
    "Winter",
    "Iron",
    "Wandering",
    "Last",
    "Red",
    "Quiet",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ArtKind {
    Dance,
    Poem,
    Music,
}

impl ArtKind {
    const ALL: [ArtKind; 3] = [ArtKind::Dance, ArtKind::Poem, ArtKind::Music];

    fn nouns(self) -> [&'static str; 4] {
        match self {
            ArtKind::Dance => ["Reel", "Round", "Stomp", "Circle"],
            ArtKind::Poem => ["Lay", "Verse", "Saga", "Lament"],
            ArtKind::Music => ["Tune", "Air", "Song", "Drone"],
        }
    }

    /// "dance", "poem" or "music".
    pub fn word(self) -> &'static str {
        match self {
            ArtKind::Dance => "dance",
            ArtKind::Poem => "poem",
            ArtKind::Music => "music",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ArtForm {
    pub name: String,
    pub folk: Folk,
    pub kind: ArtKind,
    /// The instrument a music form is played on.
    pub instrument: Option<ItemKind>,
}

impl ArtForm {
    /// "the Silver Reel (dance)".
    pub fn title(&self) -> String {
        format!("{} ({})", self.name, self.kind.word())
    }
}

/// One dance, one poem and one music form for each people, with the
/// instrument its music is played on. Drawn from its own stream so the
/// history is left as it was.
pub fn make_arts(seed: u64) -> Vec<ArtForm> {
    let mut forms = Vec::new();
    for (i, folk) in ARTISTS.into_iter().enumerate() {
        let mut rng = Rng::mixed(hash(seed, 32, i as i64, 0));
        for kind in ArtKind::ALL {
            let epithet = EPITHETS[rng.next_u64() as usize % EPITHETS.len()];
            let noun = kind.nouns()[rng.next_u64() as usize % 4];
            let instrument = (kind == ArtKind::Music).then(|| {
                if rng.next_u64().is_multiple_of(2) {
                    ItemKind::Drum
                } else {
                    ItemKind::Pipe
                }
            });
            forms.push(ArtForm {
                name: format!("the {epithet} {noun}"),
                folk,
                kind,
                instrument,
            });
        }
    }
    forms
}

impl Register {
    /// The art forms a people keep. Wildblood keep the men's.
    pub fn arts_of(&self, folk: Folk) -> Vec<usize> {
        let own = if ARTISTS.contains(&folk) {
            folk
        } else {
            Folk::Men
        };
        (0..self.arts.len())
            .filter(|&i| self.arts[i].folk == own)
            .collect()
    }
}
