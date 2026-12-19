//! The gods of each people, made with the world (see 10, Religion).

use crate::atlas::hash;
use crate::names;
use crate::people::Register;
use crate::{Folk, PersonId, Rng, Sex};

/// What a god may rule over.
pub const SPHERES: [&str; 12] = [
    "the sun",
    "the moon",
    "the harvest",
    "the forge",
    "war",
    "the sea",
    "death",
    "the hearth",
    "the hunt",
    "storms",
    "the deep earth",
    "luck",
];

/// Peoples that have a pantheon of their own. Wildblood share the men's.
const FAITHS: [Folk; 5] = [Folk::Men, Folk::Dwarf, Folk::Elf, Folk::Orc, Folk::Goblin];

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Deity {
    pub name: String,
    pub folk: Folk,
    /// Index into [`SPHERES`].
    pub sphere: u8,
}

impl Deity {
    /// "Aldric, keeper of the sun".
    pub fn title(&self) -> String {
        format!(
            "{}, keeper of {}",
            self.name,
            SPHERES[usize::from(self.sphere)]
        )
    }
}

/// Two to four gods for each people, named in its own tongue. Drawn from
/// its own stream so the history is left as it was.
pub fn make_pantheon(seed: u64) -> Vec<Deity> {
    let mut gods = Vec::new();
    for (i, folk) in FAITHS.into_iter().enumerate() {
        let mut rng = Rng::mixed(hash(seed, 30, i as i64, 0));
        let count = rng.range_i32(2, 5) as usize;
        let mut spheres: Vec<u8> = (0..SPHERES.len() as u8).collect();
        for n in 0..count {
            let pick = n + rng.next_u64() as usize % (spheres.len() - n);
            spheres.swap(n, pick);
            let sex = if n % 2 == 0 { Sex::Male } else { Sex::Female };
            gods.push(Deity {
                name: names::given(folk.tongue(), &mut rng, sex, ""),
                folk,
                sphere: spheres[n],
            });
        }
    }
    gods
}

impl Register {
    /// The gods a people worship. Wildblood worship the men's.
    pub fn gods_of(&self, folk: Folk) -> Vec<usize> {
        let faith = if FAITHS.contains(&folk) {
            folk
        } else {
            Folk::Men
        };
        (0..self.pantheon.len())
            .filter(|&i| self.pantheon[i].folk == faith)
            .collect()
    }

    /// The god a person worships, drawn from their id. Demons have none.
    pub fn deity_of(&self, person: PersonId) -> Option<u16> {
        let p = self.get(person);
        if p.demon {
            return None;
        }
        let gods = self.gods_of(p.folk);
        if gods.is_empty() {
            return None;
        }
        let mut rng = Rng::mixed(hash(self.seed, 31, i64::from(person), 0));
        Some(gods[rng.next_u64() as usize % gods.len()] as u16)
    }
}
