//! Saved games: a short header, then the world in postcard's compact
//! binary form. Scratch buffers and derived lookups are not saved; loading
//! rebuilds them from the map.

use std::fmt;

use crate::{Atlas, World};

pub(crate) const MAGIC: &[u8; 4] = b"RLSV";
/// Bump whenever a saved type changes shape, so old saves are refused
/// instead of misread.
/// 88: five ranks, saved by position, so the four old ones load as
/// Settlement, Village, Town and City; open demands of posts.
/// 89: forced weather and the debug mark, last in the world.
/// 90: the dead without a grave; the debug mark once more after the world.
/// 91: the realm whose capital the colony is.
/// 92: the fort's name and who struck which coins, last in the world.
/// 93: bones, no change of shape: an older game has no name for them.
/// 94: boxes and barrels in the stores.
/// 95: jewellery worn and gems set in things.
/// 96: what each statue shows.
/// 97: what citizens have of their own.
/// 98: magma forges and smelters, no change of shape: an older game has no
/// name for them.
/// 99: wet books and whether the world's own books are graded, last in the
/// world.
/// 100: the librarian and the copies they ask for, last in the world.
/// 101: the books people wish to write and what they saw, last in the
/// world.
/// 102: two new history records, of the First Star's blessing; no change of
/// shape, but an older game has no name for them.
/// 104, 105: never used.
/// 106: strangers' bodies and burial pits behind the rings, a last zone
/// kind and thought, and the ash of demons among the materials.
/// 107: never used.
/// 108: lying snow behind the bodies.
/// 109: the wrongs between realms behind the snow, and new history records.
/// 110: who mourns at which grave, behind the wrongs, and a last thought.
/// 111: who has a winter set and which set is on, behind the mourners; a
/// last item kind and two last thoughts.
/// 113: blood on the ground, last of all before the debug mark, in place
/// of the old marks where folk were crushed.
pub const SAVE_VERSION: u32 = 113;
/// The oldest save still read; its labor experience counts on the old
/// curve.
pub(crate) const OLD_CURVE_VERSION: u32 = 74;
/// The first version that saves waiting farms and order marks. Older ones
/// are laid out as today but for the fields added last in the world.
const TREE_ORDERS_VERSION: u32 = 78;
/// The first version that saves who is assigned to each machine.
const MANNING_VERSION: u32 = 79;
/// The first version that saves strolls.
const STROLL_VERSION: u32 = 80;
/// The first save with what furniture was made of.
const PART_MADE_VERSION: u32 = 81;
/// The first version where the player's citizen carries more than others.
const BAG_VERSION: u32 = 83;
/// The first version where workshop lines name a material.
const LINE_KINDS_VERSION: u32 = 84;
/// The first version that saves a second pick and a stairwell's.
const PICKS_VERSION: u32 = 85;
/// The first version that saves the automatic judge and offence records.
const JUDGE_VERSION: u32 = 86;
/// The first version that saves elections.
pub(crate) const ELECTION_VERSION: u32 = 87;
/// The first version that saves what post holders ask for.
const POST_DEMAND_VERSION: u32 = 88;
/// The first version that saves the debug mark, the last byte of a save.
const DEBUG_VERSION: u32 = 89;
/// The first version that saves the dead without a grave, and writes the
/// debug mark again behind the world, so that it stays the last byte.
const REMAINS_VERSION: u32 = 90;
/// The first version that saves the realm whose ruler lives in the colony.
const RULER_VERSION: u32 = 91;
/// The first version that saves the fort's name and its coins' stamps.
const COINS_VERSION: u32 = 92;
/// The first version that saves the boxes and barrels in the stores.
const STORES_VERSION: u32 = 94;
/// The first version that saves who wears plain jewellery.
const JEWELS_VERSION: u32 = 95;
/// The first version that saves what statues show.
const STATUES_VERSION: u32 = 96;
/// The first version that saves what each person has of their own.
const BELONGINGS_VERSION: u32 = 97;
/// The first version that saves wet books.
const BOOKS_VERSION: u32 = 99;
/// The first version that saves the librarian.
const LIBRARIAN_VERSION: u32 = 100;
/// The first version that saves the books people wish to write.
const OWN_BOOKS_VERSION: u32 = 101;
/// The first version that saves the list of lesser rings behind the world.
const RINGS_VERSION: u32 = 103;
/// The first version that saves strangers' bodies, behind the rings.
const STRANGERS_VERSION: u32 = 106;
/// The first version that saves lying snow, behind the strangers.
const SNOW_VERSION: u32 = 108;
/// Saves from this one on keep the wrongs between realms, behind the snow.
const FEUDS_VERSION: u32 = 109;
/// The first version that saves who mourns at which grave, behind the
/// wrongs.
const MOURNING_VERSION: u32 = 110;
/// The first version that saves winter clothes, behind the mourners.
const SETS_VERSION: u32 = 111;
/// The first version that saves blood, behind the clothes.
const BLOOD_VERSION: u32 = 113;
pub(crate) const HEADER: usize = MAGIC.len() + 4;
const ATLAS_MAGIC: &[u8; 4] = b"RLWD";
pub const ATLAS_VERSION: u32 = 27;
/// The last world file without the list of rings behind it.
const ATLAS_BEFORE_RINGS: u32 = 25;
/// The last atlas with no wrongs between realms behind its rings.
const ATLAS_BEFORE_FEUDS: u32 = 26;

#[derive(Debug, PartialEq, Eq)]
pub enum LoadError {
    NotASave,
    Version(u32),
    Corrupt(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::NotASave => write!(f, "not a Ring Legends save"),
            LoadError::Version(v) => {
                write!(
                    f,
                    "save version {v} is not supported (expected {SAVE_VERSION})"
                )
            }
            LoadError::Corrupt(why) => write!(f, "save is damaged: {why}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Whether a save that starts with `head` and ends with `last` is of a
/// fort where a debug action was used, without reading the world.
pub fn save_debug_used(head: &[u8], last: u8) -> bool {
    head.len() >= HEADER
        && head.starts_with(MAGIC)
        && u32::from_le_bytes(head[MAGIC.len()..HEADER].try_into().unwrap()) >= DEBUG_VERSION
        && last == 1
}

impl World {
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&SAVE_VERSION.to_le_bytes());
        let out = postcard::to_extend(self, out).expect("a world always serializes");
        let out = postcard::to_extend(&self.people().rings, out).expect("rings always serialize");
        let out = postcard::to_extend(&self.strangers, out).expect("bodies always serialize");
        let out = postcard::to_extend(&self.snow, out).expect("snow always serializes");
        let out = postcard::to_extend(&self.people().feuds, out).expect("feuds always serialize");
        let out = postcard::to_extend(self.mourning(), out).expect("graves always serialize");
        let out =
            postcard::to_extend(&self.sets_to_save(), out).expect("clothes always serialize");
        let mut out = postcard::to_extend(&self.blood, out).expect("blood always serializes");
        out.push(u8::from(self.debug_used()));
        out
    }

    /// These bytes as `version` wrote them, for a world with nothing in
    /// the fields it lacks.
    #[cfg(test)]
    pub(crate) fn save_bytes_as(&self, version: u32) -> Vec<u8> {
        let mut bytes = self.save_bytes();
        bytes[MAGIC.len()..HEADER].copy_from_slice(&version.to_le_bytes());
        if version < BLOOD_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let blood = postcard::to_allocvec(&self.blood).expect("blood");
            bytes.truncate(bytes.len() - blood.len());
            bytes.push(mark);
        }
        if version < SETS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let list = postcard::to_allocvec(&self.sets_to_save()).expect("clothes");
            bytes.truncate(bytes.len() - list.len());
            bytes.push(mark);
        }
        if version < MOURNING_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let list = postcard::to_allocvec(self.mourning()).expect("graves");
            bytes.truncate(bytes.len() - list.len());
            bytes.push(mark);
        }
        // The wrongs between realms are not in older saves.
        if version < FEUDS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let list = postcard::to_allocvec(&self.people().feuds).expect("feuds");
            bytes.truncate(bytes.len() - list.len());
            bytes.push(mark);
        }
        if version < SNOW_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let snow = bytes.split_off(bytes.len() - 2);
            assert_eq!(snow, [0, 0], "no snow lies");
            bytes.push(mark);
        }
        if version < STRANGERS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let none = bytes.split_off(bytes.len() - 2);
            assert_eq!(none, [0, 0], "no stranger died here");
            bytes.push(mark);
        }
        // The list of rings is not in older saves.
        if version < RINGS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let list = postcard::to_allocvec(&self.people().rings).expect("rings");
            bytes.truncate(bytes.len() - list.len());
            bytes.push(mark);
        }
        if version < OWN_BOOKS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let wishes = bytes.split_off(bytes.len() - 6);
            assert_eq!(wishes, [1, 0, 0, 0, 0, 0], "nobody has a thing to tell");
            bytes.push(mark);
        }
        if version < LIBRARIAN_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            let post = bytes.split_off(bytes.len() - 3);
            assert_eq!(post, [0, 1, 0], "no librarian");
            bytes.push(mark);
        }
        if version < BOOKS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            bytes.pop();
            assert_eq!(bytes.pop(), Some(0), "no book got wet");
            bytes.push(mark);
        }
        if version < BELONGINGS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            assert_eq!(bytes.pop(), Some(0), "nobody owns a thing");
            bytes.push(mark);
        }
        if version < STATUES_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            assert_eq!(bytes.pop(), Some(0), "no statue was made");
            bytes.push(mark);
        }
        if version < JEWELS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            for _ in 0..3 {
                assert_eq!(bytes.pop(), Some(0), "no jewellery and no gem set");
            }
            bytes.push(mark);
        }
        if version < STORES_VERSION {
            let mark = bytes.pop();
            assert_eq!(bytes.pop(), Some(0), "no store has a box");
            assert_eq!(bytes.pop(), Some(0), "no store wants a box");
            bytes.extend(mark);
        }
        if version < COINS_VERSION {
            let mark = bytes.pop().expect("the debug mark");
            assert_eq!(bytes.pop(), Some(0), "no coins were struck");
            assert_eq!(bytes.pop(), Some(0), "the fort has no name");
            bytes.push(mark);
        }
        if version < RULER_VERSION {
            let mark = bytes.pop().expect("the mark's copy");
            assert_eq!(bytes.pop(), Some(0), "no ruler lives here");
            // 89 wrote the mark only as the world's last field; 90 twice.
            if version == REMAINS_VERSION {
                bytes.push(mark);
            }
        }
        if version < REMAINS_VERSION {
            assert_eq!(bytes.pop(), Some(0), "nobody lies unburied");
        }
        if version < DEBUG_VERSION {
            assert_eq!(bytes.pop(), Some(0), "no debug action was used");
            assert_eq!(bytes.pop(), Some(0), "no weather is forced");
        }
        if version < POST_DEMAND_VERSION {
            assert_eq!(bytes.pop(), Some(0), "no post asks for anything");
        }
        if version < ELECTION_VERSION {
            assert_eq!(bytes.pop(), Some(0), "no votes were cast");
            assert_eq!(bytes.pop(), Some(0), "no election is set");
        }
        if version < JUDGE_VERSION {
            assert_eq!(bytes.pop(), Some(0), "nobody has a record");
            bytes.truncate(bytes.len() - 5);
        }
        if version < PICKS_VERSION {
            assert_eq!(bytes.pop(), Some(0), "no stairwell has a pick");
            assert_eq!(bytes.pop(), Some(0), "no waiting piece has two");
        }
        if version < LINE_KINDS_VERSION {
            assert_eq!(bytes.pop(), Some(0), "no line names a material");
        }
        if version < BAG_VERSION {
            assert_eq!(bytes.pop(), Some(0), "nobody has the slots");
        }
        if version < STROLL_VERSION {
            assert_eq!(bytes.pop(), Some(0), "nobody is strolling");
        }
        if version < PART_MADE_VERSION {
            assert_eq!(bytes.pop(), Some(0), "no fruit tree is marked");
            assert_eq!(bytes.pop(), Some(0), "nothing was put together");
        }
        if version < MANNING_VERSION {
            assert_eq!(bytes.pop(), Some(0), "nobody is assigned");
        }
        if version < TREE_ORDERS_VERSION {
            assert!(bytes.ends_with(&[0, 0]), "no order waits for a tree");
            bytes.truncate(bytes.len() - 2);
        }
        bytes
    }

    pub fn load_bytes(bytes: &[u8]) -> Result<World, LoadError> {
        if bytes.len() < HEADER || &bytes[..MAGIC.len()] != MAGIC {
            return Err(LoadError::NotASave);
        }
        let version = u32::from_le_bytes(bytes[MAGIC.len()..HEADER].try_into().unwrap());
        if !(OLD_CURVE_VERSION..=SAVE_VERSION).contains(&version) {
            return Err(LoadError::Version(version));
        }
        let mut body = std::borrow::Cow::Borrowed(&bytes[HEADER..]);
        if version < TREE_ORDERS_VERSION {
            // Two empty sets.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version < MANNING_VERSION {
            // No machine assignments.
            body.to_mut().push(0);
        }
        if version < STROLL_VERSION {
            // Nobody out for a stroll.
            body.to_mut().push(0);
        }
        if version < PART_MADE_VERSION {
            // No furniture remembers its parts, no fruit tree is marked.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version < BAG_VERSION {
            // Nobody has the slots.
            body.to_mut().push(0);
        }
        if version < LINE_KINDS_VERSION {
            // No line names a material.
            body.to_mut().push(0);
        }
        if version < PICKS_VERSION {
            // No second picks, no stairwell held to a material.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version < JUDGE_VERSION {
            // The automatic judge is off, its ladder as shipped, no records.
            body.to_mut().extend_from_slice(&[0, 2, 5, 10, 20, 0]);
        }
        if version < ELECTION_VERSION {
            // No election set, no votes.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version < POST_DEMAND_VERSION {
            // No post asks for anything.
            body.to_mut().push(0);
        }
        if version < DEBUG_VERSION {
            // No forced weather, no debug action used.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version >= REMAINS_VERSION && body.len() > 1 {
            body = body[..body.len() - 1].to_vec().into();
        }
        if version < REMAINS_VERSION {
            // Nobody lies without a grave.
            body.to_mut().push(0);
        }
        if version < RULER_VERSION {
            // No ruler lives here.
            body.to_mut().push(0);
        }
        if version < COINS_VERSION {
            // A fort without a name, no stamps.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version < STORES_VERSION {
            // No store wants or has a box or barrel.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version < JEWELS_VERSION {
            // Nobody wears plain jewellery, and no gem is set in a thing.
            body.to_mut().extend_from_slice(&[0, 0, 0]);
        }
        if version < STATUES_VERSION {
            // No statues.
            body.to_mut().push(0);
        }
        if version < BELONGINGS_VERSION {
            // Nobody owns a thing.
            body.to_mut().push(0);
        }
        if version < BOOKS_VERSION {
            // No wet books, and the world's own stay plain.
            body.to_mut().extend_from_slice(&[0, 0]);
        }
        if version < LIBRARIAN_VERSION {
            // No librarian; their copies are on, and none is in work.
            body.to_mut().extend_from_slice(&[0, 1, 0]);
        }
        if version < OWN_BOOKS_VERSION {
            // People may write; nobody wishes to, and nothing is noted.
            body.to_mut().extend_from_slice(&[1, 0, 0, 0, 0, 0]);
        }
        let (mut world, rest): (World, _) =
            postcard::take_from_bytes(&body).map_err(|e| LoadError::Corrupt(e.to_string()))?;
        let rest = if version < RINGS_VERSION {
            world.people_mut().adopt_old_rings();
            rest
        } else {
            let (rings, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            world.people_mut().rings = rings;
            rest
        };
        let rest = if version < STRANGERS_VERSION {
            rest
        } else {
            let (strangers, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            world.strangers = strangers;
            rest
        };
        let rest = if version < SNOW_VERSION {
            rest
        } else {
            let (snow, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            world.snow = snow;
            rest
        };
        let rest = if version < FEUDS_VERSION {
            rest
        } else {
            let (feuds, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            world.people_mut().feuds = feuds;
            rest
        };
        let rest = if version < MOURNING_VERSION {
            world.mourn_old_graves();
            rest
        } else {
            let (mourning, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            world.set_mourning(mourning);
            rest
        };
        let rest = if version < SETS_VERSION {
            rest
        } else {
            let (sets, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            world.take_saved_sets(sets);
            rest
        };
        let rest = if version < BLOOD_VERSION {
            world.blood_from_old_gore();
            rest
        } else {
            let (blood, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            world.set_blood(blood);
            rest
        };
        if !rest.is_empty() {
            return Err(LoadError::Corrupt(format!("{} trailing bytes", rest.len())));
        }
        world.rebuild_scratch();
        if version < SNOW_VERSION {
            world.snow_from_days_before();
        }
        world.weigh_star();
        world.drop_hauler_guild();
        world.play(None);
        if version == OLD_CURVE_VERSION {
            world.rescale_labor_experience();
        }
        world
            .check_invariants()
            .map_err(|v| LoadError::Corrupt(v.to_string()))?;
        Ok(world)
    }
}

impl Atlas {
    pub fn save_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER);
        out.extend_from_slice(ATLAS_MAGIC);
        out.extend_from_slice(&ATLAS_VERSION.to_le_bytes());
        let out = postcard::to_extend(self, out).expect("an atlas always serializes");
        let out = postcard::to_extend(&self.people.rings, out).expect("rings always serialize");
        postcard::to_extend(&self.people.feuds, out).expect("feuds always serialize")
    }

    pub fn load_bytes(bytes: &[u8]) -> Result<Atlas, LoadError> {
        if bytes.len() < HEADER || &bytes[..ATLAS_MAGIC.len()] != ATLAS_MAGIC {
            return Err(LoadError::NotASave);
        }
        let version = u32::from_le_bytes(bytes[ATLAS_MAGIC.len()..HEADER].try_into().unwrap());
        if !(ATLAS_BEFORE_RINGS..=ATLAS_VERSION).contains(&version) {
            return Err(LoadError::Version(version));
        }
        let (atlas, rest): (Atlas, _) = postcard::take_from_bytes(&bytes[HEADER..])
            .map_err(|e| LoadError::Corrupt(e.to_string()))?;
        let mut atlas = atlas;
        let rest = if version == ATLAS_BEFORE_RINGS {
            atlas.people.adopt_old_rings();
            rest
        } else {
            let (rings, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            atlas.people.rings = rings;
            rest
        };
        let rest = if version <= ATLAS_BEFORE_FEUDS {
            rest
        } else {
            let (feuds, rest) =
                postcard::take_from_bytes(rest).map_err(|e| LoadError::Corrupt(e.to_string()))?;
            atlas.people.feuds = feuds;
            rest
        };
        if !rest.is_empty() || atlas.regions().len() != (atlas.size * atlas.size) as usize {
            return Err(LoadError::Corrupt("world map has the wrong size".into()));
        }
        atlas.people.weigh_star(&atlas.factions);
        Ok(atlas)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Map, Rng};

    #[test]
    fn saves_of_the_last_versions_before_bones_load_unchanged() {
        let w = World::new(Map::layered(1, 1, 1, 5, &mut Rng::new(3)));
        for version in [
            DEBUG_VERSION,
            REMAINS_VERSION,
            RULER_VERSION,
            COINS_VERSION,
            STORES_VERSION,
            STATUES_VERSION - 1,
            BELONGINGS_VERSION - 1,
            BOOKS_VERSION - 1,
            LIBRARIAN_VERSION - 1,
            OWN_BOOKS_VERSION - 1,
            RINGS_VERSION,
            STRANGERS_VERSION,
            SNOW_VERSION,
            FEUDS_VERSION,
            MOURNING_VERSION,
            SETS_VERSION,
        ] {
            let old = World::load_bytes(&w.save_bytes_as(version)).expect("an old save loads");
            assert_eq!(old.state_hash(), w.state_hash(), "version {version}");
        }
    }

    #[test]
    fn a_save_from_before_material_picks_loads() {
        let mut w = World::new(Map::layered(1, 1, 1, 5, &mut Rng::new(3)));
        // As an old save loads.
        w.set_auto_judge(false);
        let old =
            World::load_bytes(&w.save_bytes_as(PICKS_VERSION - 1)).expect("an old save loads");
        assert_eq!(old.state_hash(), w.state_hash());
    }
}
