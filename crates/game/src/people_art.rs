//! The strips of people, drawn when first wanted and kept up to a limit,
//! and which side of a person the map view shows.

use crate::render::{self, Art, CitizenLook, Facing};
use crate::systems::sprite_strip;
use bevy::prelude::*;
use sim::{Looks, PersonId, World};
use std::collections::HashMap;

/// The most strips kept. No two people look alike, so a fort of 200 with
/// guests and a raid wants some 800 seen from every side. Three quarters of
/// this outlast a clearing, and have to hold all of those.
const LIMIT: usize = 1280;

pub(crate) struct PeopleArt {
    art: Box<dyn Art>,
    /// By whether it is a raider's strip and the look, with when each was
    /// last asked for.
    strips: HashMap<(bool, CitizenLook), (Handle<Image>, u64)>,
    asked: u64,
    limit: usize,
    /// How each person looks, and the world those were worked out in.
    looks: HashMap<PersonId, Looks>,
    world: (u64, i32, usize),
}

impl PeopleArt {
    pub(crate) fn new(art: Box<dyn Art>) -> PeopleArt {
        PeopleArt {
            art,
            strips: HashMap::new(),
            asked: 0,
            limit: LIMIT,
            looks: HashMap::new(),
            world: default(),
        }
    }

    /// How `person` looks. What can change it is a year going by, or a
    /// birth: an elf gives an ear for a child.
    pub(crate) fn looks(&mut self, world: &World, person: Option<PersonId>) -> Looks {
        let Some(id) = person else {
            return Looks::default();
        };
        let people = world.people();
        let now = (people.seed, people.year, people.len());
        if self.world != now {
            self.world = now;
            self.looks.clear();
        }
        *self
            .looks
            .entry(id)
            .or_insert_with(|| Looks::of(people, id))
    }

    pub(crate) fn citizen(
        &mut self,
        look: CitizenLook,
        images: &mut Assets<Image>,
    ) -> Handle<Image> {
        self.strip(false, look, images)
    }

    pub(crate) fn raider(
        &mut self,
        look: CitizenLook,
        images: &mut Assets<Image>,
    ) -> Handle<Image> {
        self.strip(true, look, images)
    }

    fn strip(
        &mut self,
        raider: bool,
        look: CitizenLook,
        images: &mut Assets<Image>,
    ) -> Handle<Image> {
        let look = look.seen();
        self.asked += 1;
        if let Some((strip, asked)) = self.strips.get_mut(&(raider, look)) {
            *asked = self.asked;
            return strip.clone();
        }
        if self.strips.len() >= self.limit {
            // Drop the quarter longest unasked for. A sprite still showing
            // one keeps it alive until it changes.
            let mut asked: Vec<u64> = self.strips.values().map(|s| s.1).collect();
            asked.sort_unstable();
            let cut = asked[asked.len() / 4];
            self.strips.retain(|_, s| s.1 > cut);
        }
        let (frames, pixels) = if raider {
            (
                render::raider_strip_len(),
                render::raider_strip(&*self.art, look),
            )
        } else {
            (
                render::Pose::strip_len(look.stage),
                render::citizen_strip(&*self.art, look),
            )
        };
        let strip = sprite_strip(images, self.art.sprite_px(), frames, pixels);
        self.strips
            .insert((raider, look), (strip.clone(), self.asked));
        strip
    }

    /// Strips held and the bytes of their pixels.
    #[cfg(test)]
    pub(crate) fn held(&self, images: &Assets<Image>) -> (usize, usize) {
        let bytes = self
            .strips
            .values()
            .filter_map(|(h, _)| images.get(h)?.data.as_ref().map(Vec::len))
            .sum();
        (self.strips.len(), bytes)
    }
}

/// The side shown by the map view of a person facing `way` (map steps, y
/// south), and whether the picture is mirrored. Walking up the screen
/// shows the back.
pub(crate) fn shown(way: (i32, i32), iso: bool, rot: u8) -> (Facing, bool) {
    let (x, y) = way;
    // Across and down the screen.
    let (across, down) = if iso {
        let (x, y) = match rot % 4 {
            0 => (x, y),
            1 => (-y, x),
            2 => (-x, -y),
            _ => (y, -x),
        };
        (x - y, x + y)
    } else {
        (x, y)
    };
    // On the slanted map every step but a level one goes up or down.
    let upright = if iso {
        down != 0
    } else {
        down.abs() > across.abs()
    };
    match (upright, down < 0) {
        (true, true) => (Facing::Back, false),
        (true, false) => (Facing::Front, false),
        _ => (Facing::Side, across < 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Outfit;
    use crate::render::iso::Frame;
    use sim::{LifeStage, Sex};

    const WAYS: [(i32, i32); 8] = [
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
    ];

    #[test]
    fn walking_up_the_screen_shows_the_back() {
        let flat: Vec<_> = WAYS.iter().map(|&w| shown(w, false, 0)).collect();
        let (front, back) = ((Facing::Front, false), (Facing::Back, false));
        let (right, left) = ((Facing::Side, false), (Facing::Side, true));
        assert_eq!(flat, [back, right, right, right, front, left, left, left]);
    }

    #[test]
    fn the_slanted_view_goes_by_its_own_screen_at_every_turn() {
        for rot in 0..4 {
            let frame = Frame::new(rot, (9, 9));
            let on_screen = |at: (i32, i32)| frame.screen((at.0 as f32, at.1 as f32), 0.0);
            let here = on_screen((4, 4));
            for way in WAYS {
                let there = on_screen((4 + way.0, 4 + way.1));
                let (dx, dy) = (there.0 - here.0, there.1 - here.1);
                let want = if dy > 0.0 {
                    (Facing::Back, false)
                } else if dy < 0.0 {
                    (Facing::Front, false)
                } else {
                    (Facing::Side, dx < 0.0)
                };
                assert_eq!(shown(way, true, rot), want, "{way:?} turned {rot}");
            }
        }
    }

    #[test]
    fn a_strip_is_drawn_once_and_the_oldest_dropped() {
        let mut images = Assets::<Image>::default();
        let mut people = PeopleArt::new(Box::new(render::Baked::new()));
        people.limit = 4;
        let look = |outfit, facing| CitizenLook {
            facing,
            ..CitizenLook::colony(LifeStage::Adult, Sex::Male, outfit)
        };
        let first = look(Outfit::Tunic, Facing::Front);
        let strip = people.citizen(first, &mut images);
        assert_eq!(people.citizen(first, &mut images), strip);
        assert_eq!(people.held(&images).0, 1);
        assert_ne!(people.raider(first, &mut images), strip);
        for facing in Facing::ALL {
            people.citizen(look(Outfit::Mail, facing), &mut images);
            people.citizen(first, &mut images);
        }
        assert!(people.held(&images).0 <= 4);
        assert_eq!(people.citizen(first, &mut images), strip, "still held");
    }

    /// A full fort, guests and a raid, each of them seen from every side.
    #[test]
    fn a_full_fort_a_raid_and_guests_are_drawn_once_each() {
        let people = sim::Register::every_folk_for_tests(7);
        let mut living = (0..people.len() as PersonId)
            .rev()
            .filter(|&id| people.get(id).gone.is_none())
            .step_by(4);
        let mut looks = |n: usize, outfit| -> Vec<CitizenLook> {
            let all: Vec<_> = living
                .by_ref()
                .take(n)
                .flat_map(|id| {
                    let p = people.get(id);
                    let looks = Looks::of(&people, id);
                    Facing::ALL.map(|facing| CitizenLook {
                        folk: p.folk,
                        looks,
                        facing,
                        ..CitizenLook::colony(
                            match outfit {
                                Outfit::Leather => LifeStage::Adult,
                                _ => p.stage(people.year),
                            },
                            p.sex,
                            outfit,
                        )
                    })
                })
                .collect();
            assert_eq!(all.len(), n * 3);
            all
        };
        let mut images = Assets::<Image>::default();
        let small = looks(80, Outfit::Tunic);
        let fort = looks(212, Outfit::Tunic);
        let raid = looks(40, Outfit::Leather);

        let mut people = PeopleArt::new(Box::new(render::Baked::new()));
        for &look in &small {
            people.citizen(look, &mut images);
        }
        println!("80 people: {:?}", people.held(&images));
        let mut people = PeopleArt::new(Box::new(render::Baked::new()));
        for &look in &fort[..600] {
            people.citizen(look, &mut images);
        }
        println!("200 people: {:?}", people.held(&images));
        let mut all = |people: &mut PeopleArt| -> Vec<_> {
            let citizens: Vec<_> = (fort.iter())
                .map(|&look| people.citizen(look, &mut images))
                .collect();
            let raiders = raid.iter().map(|&look| people.raider(look, &mut images));
            citizens.into_iter().chain(raiders).collect()
        };
        let first = all(&mut people);
        let needed = people.strips.len();
        // Wounds, armour and old age leave strips nobody wears any more.
        assert!(needed <= LIMIT * 3 / 4, "{needed}");
        assert!(all(&mut people) == first, "one was drawn again");
        println!(
            "with 12 guests and a raid of 40: {:?}",
            people.held(&images)
        );
    }
}
