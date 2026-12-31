//! The citizen the player lives as. While played they take no work, no
//! orders and no fright of their own: they walk where the player walks
//! them. Needs, wounds and tempers go on as for anyone, and they still
//! strike a foe who stands beside them. It is not saved: a loaded fort has
//! nobody played.

use super::{CitizenId, MOVE_TICKS, World};
use crate::{LifeStage, Pos};

/// Steps the played citizen may be behind the player.
const TRAIL: usize = 4;

impl World {
    pub fn played(&self) -> Option<CitizenId> {
        self.citizens
            .iter()
            .find(|(_, c)| c.played)
            .map(|(id, _)| id)
    }

    /// Any citizen but a baby or someone in a cell.
    pub fn may_play(&self, cid: CitizenId) -> bool {
        self.citizens.get(cid).is_some_and(|c| c.jail.is_none())
            && self.stage_of(cid) != LifeStage::Baby
    }

    /// Ticks this citizen takes over a level step just now.
    pub fn stride(&self, cid: CitizenId) -> u32 {
        self.citizens.get(cid).map_or(MOVE_TICKS, |c| {
            (MOVE_TICKS + c.body.slowness())
                .saturating_add_signed(c.mind.step_shift(self.tick))
                .max(1)
        })
    }

    /// The player becomes `who`, or nobody; whoever they were goes back to
    /// a life of their own where they stand.
    pub(super) fn play(&mut self, who: Option<CitizenId>) {
        if who.is_some_and(|cid| !self.may_play(cid)) || who == self.played() {
            return;
        }
        if let Some(was) = self.played() {
            let c = self.citizens.get_mut(was).expect("live");
            c.played = false;
            c.path.clear();
        }
        let Some(cid) = who else {
            return;
        };
        self.abandon(cid);
        self.strolls.remove(&cid);
        if self
            .citizens
            .get(cid)
            .is_some_and(|c| c.tool.is_some_and(|t| !t.held))
        {
            self.drop_tool(cid);
        }
        self.citizens.get_mut(cid).expect("live").played = true;
    }

    /// Walks the played citizen to a tile near them. One who has fallen
    /// asleep on their feet stays down.
    pub(super) fn walk_played(&mut self, to: Pos) {
        let Some(cid) = self.played() else {
            return;
        };
        let c = self.citizens.get_mut(cid).expect("live");
        let at = c.pos;
        c.path.clear();
        if c.errand.is_some() || at == to || !self.connected(at, to) {
            return;
        }
        let mut path = Vec::new();
        self.search.best(&self.map, at, &mut path, 0, |p| {
            (p == to).then_some((0, ()))
        });
        if path.len() <= TRAIL {
            self.citizens.get_mut(cid).expect("live").path = path;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::world::fight::tests::scene;
    use crate::world::testkit::{Z, citizen, folk, hall};
    use crate::world::{Need, World};
    use crate::{
        Area, CitizenId, Command, CrimeKind, DigKind, DigOrder, Event, HEALTH, ItemKind, LifeStage,
        Pos, Shape, Tile, Verdict, ZoneKind, material,
    };

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn pos(w: &World, c: CitizenId) -> Pos {
        w.citizens().get(c).expect("live").pos
    }

    fn play(w: &mut World, citizen: Option<CitizenId>) {
        w.submit(Command::Play { citizen });
        w.apply_pending();
    }

    fn walk(w: &mut World, to: Pos) {
        w.submit(Command::Walk { to });
        w.apply_pending();
    }

    fn steps(w: &mut World, n: u32) {
        for _ in 0..n {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()), "tick {}", w.tick());
        }
    }

    #[test]
    fn the_player_walks_at_a_citizens_pace() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        assert_eq!(w.played(), None);
        play(&mut w, Some(c));
        assert_eq!(w.played(), Some(c));
        steps(&mut w, 50);
        assert_eq!(pos(&w, c), at(5, 5), "stands where it was left");
        walk(&mut w, at(8, 5));
        let stride = w.stride(c);
        steps(&mut w, stride + 1);
        assert_eq!(pos(&w, c), at(7, 5));
        steps(&mut w, stride);
        assert_eq!(pos(&w, c), at(8, 5));
        // Too far to have been walked to since the last frame.
        walk(&mut w, at(20, 5));
        steps(&mut w, 20);
        assert_eq!(pos(&w, c), at(8, 5));
    }

    #[test]
    fn a_new_step_replaces_the_last_and_a_wall_refuses_it() {
        let mut w = hall();
        w.map.set(at(5, 6), Tile::new(material::STONE, Shape::Wall));
        w.reach.rebuild(&w.map);
        let c = citizen(&mut w, 5, 5);
        play(&mut w, Some(c));
        walk(&mut w, at(5, 6));
        steps(&mut w, 10);
        assert_eq!(pos(&w, c), at(5, 5));
        walk(&mut w, at(8, 5));
        walk(&mut w, at(4, 5));
        steps(&mut w, 10);
        assert_eq!(pos(&w, c), at(4, 5));
        walk(&mut w, at(6, 5));
        walk(&mut w, at(4, 5));
        steps(&mut w, 10);
        assert_eq!(pos(&w, c), at(4, 5), "sent back to where it stands");
    }

    #[test]
    fn nobody_else_is_walked() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        walk(&mut w, at(6, 5));
        assert!(w.citizens().get(c).expect("live").path.is_empty());
    }

    #[test]
    fn the_played_take_no_work_until_let_go() {
        let mut w = hall();
        w.map.set(at(8, 5), Tile::new(material::STONE, Shape::Wall));
        w.reach.rebuild(&w.map);
        let c = citizen(&mut w, 5, 5);
        play(&mut w, Some(c));
        w.submit(Command::AddItem {
            at: at(3, 5),
            kind: ItemKind::Pick,
            material: material::STONE,
        });
        w.submit(Command::Designate {
            area: Area::single(at(8, 5)),
            order: DigOrder::new(DigKind::Floor),
        });
        steps(&mut w, 300);
        assert_eq!(pos(&w, c), at(5, 5));
        assert_eq!(w.jobs().iter().count(), 1);
        assert_eq!(w.citizens().get(c).expect("live").tool, None);
        play(&mut w, None);
        assert_eq!(w.played(), None);
        steps(&mut w, 600);
        assert_eq!(w.jobs().iter().count(), 0, "dug once let go");
    }

    #[test]
    fn becoming_someone_drops_what_they_were_at_and_frees_the_last() {
        let mut w = hall();
        let a = citizen(&mut w, 5, 5);
        let b = citizen(&mut w, 9, 5);
        let mind = w.citizens.get_mut(b).expect("live");
        mind.errand = Some(crate::Errand {
            need: Need::Sleep,
            at: at(9, 5),
        });
        play(&mut w, Some(a));
        walk(&mut w, at(6, 5));
        play(&mut w, Some(b));
        assert_eq!(w.played(), Some(b));
        assert!(w.citizens().get(a).expect("live").path.is_empty());
        assert!(!w.asleep(b));
        assert_eq!(w.citizens().iter().filter(|(_, c)| c.played).count(), 1);
    }

    #[test]
    fn a_sentence_ends_it_and_a_prisoner_is_not_played() {
        let mut w = hall();
        let c = folk(&mut w, 1)[0].0;
        play(&mut w, Some(c));
        w.submit(Command::SetZone {
            area: Area::single(at(30, 10)),
            zone: Some(ZoneKind::Jail),
        });
        w.apply_pending();
        w.commit_crime(CrimeKind::Theft, c, None);
        w.crimes[0].solved = true;
        w.sentence(0, Verdict::Jail(2));
        assert!(w.citizens().get(c).expect("live").jail.is_some());
        assert_eq!(w.played(), None);
        assert!(!w.may_play(c));
        play(&mut w, Some(c));
        assert_eq!(w.played(), None);
    }

    #[test]
    fn a_child_is_played_but_a_baby_is_not() {
        let mut w = scene(1, 0);
        let c = w.citizens().iter().next().expect("one").0;
        let p = w.citizens().get(c).expect("live").person.expect("known");
        let born = w.people.get(p).born;
        for (age, stage, may) in [(0, LifeStage::Baby, false), (8, LifeStage::Child, true)] {
            w.people.year = born + age;
            assert_eq!(w.stage_of(c), stage);
            assert_eq!(w.may_play(c), may, "{stage:?}");
        }
    }

    #[test]
    fn hunger_does_not_move_the_played_and_kills_them_at_the_end() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        play(&mut w, Some(c));
        let def = Need::Hunger.def();
        let needs = &mut w.citizens.get_mut(c).expect("live").needs;
        needs.set(Need::Thirst, 0);
        needs.set(Need::Sleep, 0);
        needs.set(Need::Hunger, def.limit - 30);
        steps(&mut w, 20);
        assert_eq!(pos(&w, c), at(5, 5));
        steps(&mut w, 15);
        assert!(!w.citizens().contains(c));
        assert_eq!(w.played(), None);
    }

    #[test]
    fn the_worn_out_drop_and_sleep_until_rested() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        play(&mut w, Some(c));
        let def = Need::Sleep.def();
        let needs = &mut w.citizens.get_mut(c).expect("live").needs;
        *needs = Default::default();
        needs.set(Need::Sleep, def.limit - 2);
        steps(&mut w, 5);
        assert!(w.asleep(c));
        walk(&mut w, at(7, 5));
        steps(&mut w, 10);
        assert_eq!(pos(&w, c), at(5, 5), "walked asleep");
        let mut rested = false;
        for _ in 0..def.limit {
            w.step();
            rested |= w
                .events()
                .iter()
                .any(|e| matches!(e, Event::NeedMet { citizen, .. } if *citizen == c));
            if rested {
                break;
            }
        }
        assert!(rested && !w.asleep(c));
        walk(&mut w, at(7, 5));
        steps(&mut w, 10);
        assert_eq!(pos(&w, c), at(7, 5));
    }

    #[test]
    fn the_played_hold_their_ground_and_strike_who_is_beside_them() {
        let mut w = scene(1, 1);
        let c = w.citizens().iter().next().expect("one").0;
        let foe = w.raiders.iter().next().expect("one").1.pos;
        let here = foe.offset(-1, 0, 0);
        w.citizens.get_mut(c).expect("live").pos = here;
        play(&mut w, Some(c));
        let mut struck = false;
        for _ in 0..400 {
            w.step();
            struck |= w.raiders.iter().any(|(_, r)| r.health() < HEALTH);
            let Some(me) = w.citizens().get(c) else {
                break;
            };
            assert_eq!(me.pos, here, "moved by itself at tick {}", w.tick());
        }
        assert!(struck);
    }

    #[test]
    fn a_loaded_fort_has_nobody_played() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        play(&mut w, Some(c));
        assert_ne!(w.state_hash(), {
            let mut alone = hall();
            citizen(&mut alone, 5, 5);
            alone.state_hash()
        });
        let back = World::load_bytes(&w.save_bytes()).expect("loads");
        assert!(back.citizens().contains(c));
        assert_eq!(back.played(), None);
    }
}
