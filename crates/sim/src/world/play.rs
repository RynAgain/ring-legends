//! The citizen the player lives as. While played they take no work, no
//! orders and no fright of their own: they walk where the player walks
//! them. Needs, wounds and tempers go on as for anyone, and they still
//! strike a foe who stands beside them. It is not saved: a loaded fort has
//! nobody played.

use super::mechanism::Mech;
use super::needs::{Errand, Stage};
use super::{CitizenId, Furniture, MOVE_TICKS, Need, World, ZoneKind};
use crate::{DigKind, LifeStage, Pos, Shape, material};

/// Steps the played citizen may be behind the player.
const TRAIL: usize = 4;
/// Steps a deed may take the citizen: round a corner at most.
const ARM: usize = 2;

/// What the player can do by hand with a thing near their citizen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Deed {
    Eat,
    Drink,
    Sleep,
    Pull,
    /// Locks a door or hatch.
    Lock,
    Unlock,
    /// Takes up a thing.
    Take,
    /// Takes up as much of the goods as one carries.
    TakeLoad,
    TakeOne,
    /// Eats one of what is in hand.
    EatHeld,
    DrinkHeld,
    /// Lays down what is in hand.
    Drop,
    /// Digs the tile, or takes down what stands there.
    Dig(DigKind),
    Fell,
    /// Puts what is in hand to a planned piece.
    Bring,
    Build,
    /// Makes something at a bench: one, or on and on.
    Make {
        recipe: u8,
        on: bool,
    },
}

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
    pub(crate) fn play(&mut self, who: Option<CitizenId>) {
        if who.is_some_and(|cid| !self.may_play(cid) || self.played() == who) {
            return;
        }
        self.live_on();
        if let Some(was) = self.bag().map(|b| b.who).filter(|&was| who != Some(was)) {
            self.keep_tool(was);
            self.unpack(was);
        }
        let Some(cid) = who else {
            return;
        };
        self.abandon(cid);
        self.strolls.remove(&cid);
        self.open_bag(cid);
        self.citizens.get_mut(cid).expect("live").played = true;
    }

    /// The played citizen goes back to a life of their own where they
    /// stand, still carrying what they have.
    pub(super) fn live_on(&mut self) {
        let Some(cid) = self.played() else {
            return;
        };
        self.let_go();
        self.keep_tool(cid);
        let c = self.citizens.get_mut(cid).expect("live");
        c.played = false;
        c.path.clear();
    }

    /// What the played citizen can do with the thing at `at`, the likeliest
    /// first.
    pub fn deeds(&self, at: Pos) -> Vec<Deed> {
        let Some(cid) = self.played() else {
            return Vec::new();
        };
        let c = self.citizens.get(cid).expect("live");
        let near = (at.x - c.pos.x).abs().max((at.y - c.pos.y).abs()) <= 1;
        let mut deeds = Vec::new();
        if c.errand.is_some() || !(near || self.bench_near(at).is_some()) {
            return deeds;
        }
        let mut later = Vec::new();
        self.work_deeds(cid, at, &mut deeds, &mut later);
        if at.z != c.pos.z {
            if at == c.pos.offset(at.x - c.pos.x, at.y - c.pos.y, -1) && self.draws_here(c.pos, at)
            {
                deeds.push(Deed::Drink);
            }
            deeds.append(&mut later);
            return deeds;
        }
        match self.mechs.get(&at) {
            Some(Mech::Lever(_)) if self.stage_of(cid) >= LifeStage::Adult => {
                deeds.push(Deed::Pull);
            }
            Some(Mech::Door(g) | Mech::Hatch(g)) if g.shut => deeds.push(Deed::Unlock),
            Some(Mech::Door(_) | Mech::Hatch(_)) if at != c.pos => deeds.push(Deed::Lock),
            _ => {}
        }
        let mut sated = Vec::new();
        let mut offer = |need: Need, deed: Deed| match c.needs.stage(need) {
            Stage::Fine => sated.push(deed),
            _ => deeds.push(deed),
        };
        if self.relief_at(Need::Hunger, at) {
            offer(Need::Hunger, Deed::Eat);
        }
        if self.draws_here(c.pos, at) || self.drink_lies_at(at) {
            offer(Need::Thirst, Deed::Drink);
        }
        if self.can_take_item(at) {
            deeds.push(Deed::Take);
        }
        let most = self.takes_up(at);
        if most > 0 {
            deeds.push(Deed::TakeLoad);
        }
        if most > 1 {
            deeds.push(Deed::TakeOne);
        }
        deeds.append(&mut sated);
        deeds.append(&mut later);
        if at == c.pos {
            if self.relief_in_hand(Need::Hunger).is_some() {
                deeds.push(Deed::EatHeld);
            }
            if self.relief_in_hand(Need::Thirst).is_some() {
                deeds.push(Deed::DrinkHeld);
            }
            if self.in_hand().is_some() {
                deeds.push(Deed::Drop);
            }
        }
        if self.may_sleep_at(cid, at) {
            deeds.push(Deed::Sleep);
        }
        deeds
    }

    /// Whether `at` is the water or well someone standing at `here` would
    /// drink from.
    fn draws_here(&self, here: Pos, at: Pos) -> bool {
        let wet = self.map.get(at).is_some_and(|t| {
            (t.material() == material::WATER && t.shape() == Shape::Liquid)
                || (t.material() == material::ICE && t.shape() == Shape::Floor)
        });
        let well = matches!(
            self.furniture.get(&at),
            Some(Furniture::Well | Furniture::Cistern)
        );
        (wet || well) && self.drinks_at(here)
    }

    fn drink_lies_at(&self, at: Pos) -> bool {
        self.full_barrel_at(at).is_some()
            || self.piles.get(&at).is_some_and(|p| {
                Need::Thirst.relief().contains(&p.material) && p.amount > p.reserved
            })
    }

    /// A bed nobody lies in and nobody else owns, or the floor underfoot.
    fn may_sleep_at(&self, cid: CitizenId, at: Pos) -> bool {
        let c = self.citizens.get(cid).expect("live");
        if self.furniture.get(&at) != Some(&Furniture::Bed) {
            return at == c.pos;
        }
        let taken = self.citizens.iter().any(|(id, other)| {
            id != cid
                && other
                    .errand
                    .is_some_and(|e| e.need == Need::Sleep && e.at == at)
        });
        !taken
            && self.zone_at(at).is_none_or(|(_, zone)| match zone.kind {
                ZoneKind::Bedroom => zone.houses(cid),
                ZoneKind::Hospital => c.needs_care(),
                ZoneKind::Jail => false,
                _ => true,
            })
    }

    pub(super) fn do_deed(&mut self, at: Pos, deed: Deed) {
        let Some(cid) = self.played() else {
            return;
        };
        let offered = match deed {
            Deed::Make { recipe, .. } => self.can_make(at, recipe) == Ok(()),
            _ => self.deeds(at).contains(&deed),
        };
        if !offered {
            return;
        }
        if deed.is_work() {
            return self.set_to_work(cid, at, deed);
        }
        self.let_go();
        let here = self.citizens.get(cid).expect("live").pos;
        let (need, to) = match deed {
            Deed::Pull => {
                // Whoever was on the way would throw it back again.
                let puller = self.citizens.iter().find(|(_, c)| c.pull == Some(at));
                if let Some((other, _)) = puller {
                    self.drop_pull(other);
                }
                self.pull_lever(at);
                return;
            }
            Deed::Lock | Deed::Unlock => {
                self.set_gate(at, deed == Deed::Lock);
                return;
            }
            Deed::Take => return self.take_item(cid, at),
            Deed::TakeLoad => return self.take_units(at, super::CARRY),
            Deed::TakeOne => return self.take_units(at, 1),
            Deed::EatHeld => return self.relieve_from_hand(cid, Need::Hunger),
            Deed::DrinkHeld => return self.relieve_from_hand(cid, Need::Thirst),
            Deed::Drop => return self.drop_hand(),
            Deed::Bring => return self.bring_from_hand(at),
            Deed::Dig(_) | Deed::Fell | Deed::Build | Deed::Make { .. } => unreachable!("work"),
            Deed::Eat => (Need::Hunger, at),
            Deed::Drink if self.draws_here(here, at) => (Need::Thirst, here),
            Deed::Drink => (Need::Thirst, at),
            Deed::Sleep => (Need::Sleep, at),
        };
        let mut path = Vec::new();
        if here != to {
            self.search.best(&self.map, here, &mut path, 0, |p| {
                (p == to).then_some((0, ()))
            });
            if path.is_empty() || path.len() > ARM {
                return;
            }
        }
        let c = self.citizens.get_mut(cid).expect("live");
        c.path = path;
        c.errand = Some(Errand { need, at: to });
    }

    /// Walks the played citizen to a tile near them, leaving a meal or
    /// their sleep. The worn out sleep on.
    pub(super) fn walk_played(&mut self, to: Pos) {
        let Some(cid) = self.played() else {
            return;
        };
        let c = self.citizens.get(cid).expect("live");
        let at = c.pos;
        if self.asleep(cid) && c.needs.stage(Need::Sleep) >= Stage::Urgent {
            return;
        }
        let c = self.citizens.get_mut(cid).expect("live");
        c.path.clear();
        c.errand = None;
        if at == to || !self.connected(at, to) {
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
    use crate::world::{Deed, Furniture, Need, World};
    use crate::{
        Area, CitizenId, Command, CrimeKind, DigKind, DigOrder, Event, HEALTH, ItemKind, LifeStage,
        MechKind, Pos, Shape, Tile, Verdict, ZoneKind, material,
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
    fn the_automatic_judge_takes_the_played_citizen_to_a_cell() {
        let mut w = hall();
        let folk = folk(&mut w, 2);
        let (c, sheriff) = (folk[0].0, folk[1].0);
        play(&mut w, Some(c));
        w.submit(Command::SetZone {
            area: Area::single(at(30, 10)),
            zone: Some(ZoneKind::Jail),
        });
        w.submit(Command::Appoint {
            post: crate::Post::Sheriff,
            citizen: sheriff,
        });
        w.apply_pending();
        w.commit_crime(CrimeKind::Theft, c, None);
        w.crimes[0].solved = true;
        steps(&mut w, 50);
        assert!(w.citizens().get(c).expect("live").jail.is_some());
        assert_eq!(w.played(), None);
        assert_eq!(w.check_invariants(), Ok(()));
        play(&mut w, None);
        steps(&mut w, 50);
        assert_eq!(w.check_invariants(), Ok(()));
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

    fn act(w: &mut World, at: Pos, deed: Deed) {
        w.submit(Command::Do { at, deed });
        w.apply_pending();
    }

    fn need(w: &World, c: CitizenId, need: Need) -> u16 {
        w.citizens().get(c).expect("live").needs.get(need)
    }

    fn hungry(w: &mut World, c: CitizenId) {
        for need in [Need::Hunger, Need::Thirst] {
            let needs = &mut w.citizens.get_mut(c).expect("live").needs;
            needs.set(need, need.def().seek);
        }
    }

    #[test]
    fn the_played_eat_and_drink_what_lies_beside_them() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        w.add_goods(at(6, 5), material::PEARS, 2);
        w.add_goods(at(4, 5), material::BREW, 1);
        w.add_goods(at(8, 5), material::PEARS, 1);
        // A table set nearby does not draw them away from where they are.
        w.furniture.insert(at(5, 9), Furniture::Chair);
        w.furniture.insert(at(5, 10), Furniture::Table);
        assert_eq!(w.deeds(at(6, 5)), [], "nobody is played");
        play(&mut w, Some(c));
        assert_eq!(
            w.deeds(at(6, 5)),
            [Deed::TakeLoad, Deed::TakeOne, Deed::Eat]
        );
        hungry(&mut w, c);
        let (eat, drink) = (w.deeds(at(6, 5)), w.deeds(at(4, 5)));
        assert_eq!(eat, [Deed::Eat, Deed::TakeLoad, Deed::TakeOne]);
        assert_eq!(drink, [Deed::Drink, Deed::TakeLoad]);
        assert_eq!(w.deeds(at(8, 5)), [], "out of reach");
        act(&mut w, at(8, 5), Deed::Eat);
        act(&mut w, at(6, 5), Deed::Drink);
        steps(&mut w, 30);
        assert_eq!(pos(&w, c), at(5, 5));
        act(&mut w, at(6, 5), Deed::Eat);
        steps(&mut w, 30);
        assert_eq!(pos(&w, c), at(6, 5));
        assert_eq!(w.piles[&at(6, 5)].amount, 1);
        assert!(need(&w, c, Need::Hunger) < Need::Hunger.def().seek);
        walk(&mut w, at(5, 5));
        steps(&mut w, 15);
        act(&mut w, at(4, 5), Deed::Drink);
        steps(&mut w, 30);
        assert!(!w.piles.contains_key(&at(4, 5)));
        assert!(need(&w, c, Need::Thirst) < 40);
    }

    #[test]
    fn water_is_drunk_from_the_bank() {
        for down in [0, -1] {
            let mut w = hall();
            let water = at(6, 5).offset(0, 0, down);
            w.map.set(water, Tile::new(material::WATER, Shape::Liquid));
            if down < 0 {
                w.map.set(at(6, 5), Tile::new(material::AIR, Shape::Open));
            }
            w.reach.rebuild(&w.map);
            w.reach_version += 1;
            let c = citizen(&mut w, 5, 5);
            play(&mut w, Some(c));
            hungry(&mut w, c);
            assert_eq!(w.deeds(water), [Deed::Drink]);
            act(&mut w, water, Deed::Drink);
            steps(&mut w, 2);
            assert_eq!(pos(&w, c), at(5, 5));
            assert!(need(&w, c, Need::Thirst) < 5);
        }
    }

    #[test]
    fn a_step_wakes_a_sleeper_who_is_not_worn_out() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        w.furniture.insert(at(6, 5), Furniture::Bed);
        play(&mut w, Some(c));
        let needs = &mut w.citizens.get_mut(c).expect("live").needs;
        needs.set(Need::Sleep, Need::Sleep.def().seek);
        act(&mut w, at(6, 5), Deed::Sleep);
        steps(&mut w, 20);
        assert!(w.asleep(c) && pos(&w, c) == at(6, 5));
        assert_eq!(w.deeds(at(6, 5)), [], "asleep");
        walk(&mut w, at(6, 5));
        assert!(!w.asleep(c));
        assert!(need(&w, c, Need::Sleep) < Need::Sleep.def().seek);
        // The floor will do.
        walk(&mut w, at(5, 5));
        steps(&mut w, 15);
        act(&mut w, at(5, 5), Deed::Sleep);
        steps(&mut w, 2);
        assert!(w.asleep(c));
    }

    #[test]
    fn a_bed_in_use_or_of_another_is_not_offered() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        let other = citizen(&mut w, 9, 5);
        let bed = at(6, 5);
        w.furniture.insert(bed, Furniture::Bed);
        play(&mut w, Some(c));
        assert_eq!(w.deeds(bed), [Deed::Sleep]);
        w.citizens.get_mut(other).expect("live").errand = Some(crate::Errand {
            need: Need::Sleep,
            at: bed,
        });
        assert_eq!(w.deeds(bed), []);
        w.citizens.get_mut(other).expect("live").errand = None;
        w.submit(Command::SetZone {
            area: Area::single(bed),
            zone: Some(ZoneKind::Bedroom),
        });
        w.apply_pending();
        for (owner, free) in [(other, false), (c, true)] {
            let (zone, _) = w.zone_at(bed).expect("a bedroom");
            w.submit(Command::AssignBedroom {
                zone,
                citizen: Some(owner),
            });
            w.apply_pending();
            assert_eq!(w.deeds(bed) == [Deed::Sleep], free);
        }
    }

    #[test]
    fn levers_and_doors_answer_the_hand_at_once() {
        let mut w = hall();
        let c = citizen(&mut w, 5, 5);
        let other = citizen(&mut w, 9, 5);
        let (lever, door) = (at(6, 5), at(5, 6));
        for (p, kind) in [(lever, MechKind::Lever), (door, MechKind::Door)] {
            w.submit(Command::PlaceMechanism {
                area: Area::single(p),
                kind,
            });
        }
        w.submit(Command::LinkLever {
            lever,
            target: door,
            on: true,
        });
        w.apply_pending();
        play(&mut w, Some(c));
        assert_eq!(w.deeds(door), [Deed::Lock]);
        // One sent to the same lever does not undo it.
        w.submit(Command::PullLever { lever });
        for _ in 0..50 {
            w.step();
            if w.citizens().get(other).expect("live").pull == Some(lever) {
                break;
            }
        }
        assert_eq!(w.citizens().get(other).expect("live").pull, Some(lever));
        act(&mut w, lever, Deed::Pull);
        assert!(w.barred(door));
        steps(&mut w, 60);
        assert!(w.barred(door));
        assert_eq!(pos(&w, c), at(5, 5));
        assert_eq!(w.deeds(door), [Deed::Unlock]);
        act(&mut w, door, Deed::Unlock);
        assert!(!w.barred(door));
        act(&mut w, door, Deed::Lock);
        assert!(w.barred(door));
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
