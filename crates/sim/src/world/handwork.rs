//! Work the player's citizen does by hand in first person: digging,
//! felling, building and making things. It is the fort's own work on the fort's own
//! orders, so it takes as long and teaches as much. Where nobody ordered
//! it, the order is there only while the work goes on.

use super::bag::Load;
use super::build::Build;
use super::trees::Fell;
use super::{
    Area, BUILD_TICKS, CitizenId, DIG_TICKS, Deed, FELL_TICKS, ItemKind, World, workable_from,
};
use crate::{DigKind, DigOrder, Labors, Pos, Shape};

/// What the order was before the player set to work on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    None,
    Plan,
    Ordered,
}

/// The last work the player set to, so it goes on where it was left.
#[derive(Debug, Clone, Copy)]
pub(super) struct HandWork {
    at: Pos,
    deed: Deed,
    before: Before,
    progress: u32,
    going: bool,
}

impl Deed {
    /// Whether it goes on for as long as the player holds on.
    pub fn is_work(self) -> bool {
        matches!(
            self,
            Deed::Dig(_) | Deed::Fell | Deed::Build | Deed::Make { .. }
        )
    }
}

impl World {
    /// The work the played citizen is at, where, and how far along from 0
    /// to 1.
    pub fn at_work(&self) -> Option<(Pos, Deed, f32)> {
        let w = self.handwork.filter(|w| w.going)?;
        let cid = self.played()?;
        let done = self.hand_progress(cid, w)? as f32;
        let ticks = match w.deed {
            Deed::Dig(_) => self.work_ticks(cid, Labors::MINING, DIG_TICKS),
            Deed::Fell => self.work_ticks(cid, Labors::WOODCUTTING, FELL_TICKS),
            Deed::Make { .. } => self.bench_ticks(cid, w.at),
            _ => self.work_ticks(cid, Labors::BUILDING, BUILD_TICKS),
        };
        Some((w.at, w.deed, done / ticks as f32))
    }

    /// What a plain click does with the thing at `at`: the likeliest deed,
    /// but never one that tears up floors or takes things down unasked.
    pub fn first_deed(&self, at: Pos) -> Option<Deed> {
        self.deeds(at).into_iter().find(|&deed| match deed {
            Deed::Dig(DigKind::Floor) => true,
            Deed::Dig(_) => self.job_at.contains_key(&at),
            _ => true,
        })
    }

    pub(super) fn able(&self, cid: CitizenId, labor: Labors) -> bool {
        self.allowed_labors(cid).contains(labor)
            && self.citizens.get(cid).is_some_and(|c| c.body.hands_free())
    }

    fn tool_in_hand(&self, kind: ItemKind) -> bool {
        matches!(self.in_hand(), Some(Load::Item(i)) if self.items.get(i).is_some_and(|i| i.kind == kind))
    }

    /// Work to do at `at`: `first` is what was ordered or what the tool in
    /// hand is for, `later` what has to be asked for.
    pub(super) fn work_deeds(
        &self,
        cid: CitizenId,
        at: Pos,
        first: &mut Vec<Deed>,
        later: &mut Vec<Deed>,
    ) {
        let here = self.citizens.get(cid).expect("live").pos;
        if let Some(site) = self.sites.get(&at)
            && self.builds_from(here, at)
        {
            if self.fits_from_hand(at).is_some() {
                first.push(Deed::Bring);
            }
            if site.supplied() && self.able(cid, Labors::BUILDING) {
                first.push(Deed::Build);
            }
        }
        if let Some(bench) = self.bench_near(at)
            && let shop = &self.workshops[&bench]
            && (shop.orders > 0 || self.handwork.is_some_and(|w| w.at == bench))
            && self.can_make(at, shop.recipe).is_ok()
        {
            let recipe = shop.recipe;
            first.push(Deed::Make { recipe, on: true });
        }
        if self.tool_in_hand(ItemKind::Axe)
            && self.able(cid, Labors::WOODCUTTING)
            && self
                .standing_at(at)
                .is_some_and(|base| base == here || base.touches_horizontally(here))
        {
            first.push(Deed::Fell);
        }
        if !self.tool_in_hand(ItemKind::Pick) || !self.able(cid, Labors::MINING) {
            return;
        }
        let reach = |kind: &DigKind| workable_from(&self.map, here, at, *kind, 0);
        if let Some(job) = self.job_at.get(&at).and_then(|&id| self.jobs.get(id)) {
            if reach(&job.kind) {
                first.push(Deed::Dig(job.kind));
            }
            return;
        }
        let Some(tile) = self.map.get(at) else {
            return;
        };
        let built = tile.shape() == Shape::Wall && tile.built();
        for kind in DigKind::ALL {
            let sinks = matches!(kind, DigKind::Stair | DigKind::Channel);
            if !reach(&kind)
                || !self.takes_dig(at, kind)
                || (built && kind != DigKind::Deconstruct)
                || (sinks && self.standing_at(at).is_some())
            {
                continue;
            }
            match kind {
                DigKind::Floor => first.push(Deed::Dig(kind)),
                _ => later.push(Deed::Dig(kind)),
            }
        }
    }

    /// Whether someone at `here` can work the site at `site`: from beside
    /// it, or where a builder would stand.
    pub(super) fn builds_from(&self, here: Pos, site: Pos) -> bool {
        here.touches_horizontally(site) || self.site_stands(site).contains(&here)
    }

    /// Units of what is in hand the site at `at` still needs.
    fn fits_from_hand(&self, at: Pos) -> Option<u16> {
        let site = self.sites.get(&at)?;
        match self.in_hand()? {
            Load::Goods { material, amount } => {
                let wanted = match site.wanted(material) {
                    0 => site.wanted_mixed(material),
                    n => n,
                };
                Some(wanted.min(amount)).filter(|&n| n > 0)
            }
            Load::Item(i) => (site.wanted_item() == Some(self.items.get(i)?.kind)).then_some(1),
        }
    }

    /// Puts what is in hand to the site at `at`, whoever else was building
    /// it.
    pub(super) fn bring_from_hand(&mut self, at: Pos) {
        let Some(units) = self.fits_from_hand(at) else {
            return;
        };
        if let Some(other) = self.sites[&at].builder {
            self.drop_build(other);
        }
        let bag = self.bag.as_mut().expect("something is in hand");
        let slot = &mut bag.slots[usize::from(bag.hand)];
        let site = self.sites.get_mut(&at).expect("fits it");
        match slot {
            Some(Load::Goods { material, amount }) => {
                site.deliver(*material, units);
                *amount -= units;
                if *amount == 0 {
                    *slot = None;
                }
            }
            Some(Load::Item(i)) => {
                let item = self.items.get_mut(*i).expect("live");
                (item.at, item.carrier) = (at, None);
                site.item = Some(*i);
                *slot = None;
            }
            None => unreachable!("something fits"),
        }
        self.rooms_version += 1;
        self.goods_version += 1;
    }

    /// Sets the played citizen to `deed`, in the place of whoever was at
    /// it. Called for a deed that is offered.
    pub(super) fn set_to_work(&mut self, cid: CitizenId, at: Pos, deed: Deed) {
        let at = match deed {
            Deed::Fell => self.standing_at(at).expect("offered"),
            Deed::Make { .. } => self.bench_near(at).expect("offered"),
            _ => at,
        };
        if self
            .handwork
            .is_some_and(|w| w.going && (w.at, w.deed) == (at, deed))
        {
            return;
        }
        self.let_go();
        let left = self
            .handwork
            .filter(|w| (w.at, w.deed) == (at, deed))
            .map_or(0, |w| w.progress);
        let before = match deed {
            Deed::Dig(kind) => self.take_dig(cid, at, kind, left),
            Deed::Fell => self.take_fell(cid, at, left),
            Deed::Build => {
                if let Some(other) = self.sites[&at].builder {
                    self.drop_build(other);
                }
                self.sites.get_mut(&at).expect("offered").builder = Some(cid);
                self.citizens.get_mut(cid).expect("live").build = Some(Build {
                    site: at,
                    fetch: None,
                    item: None,
                    up: None,
                });
                Before::Ordered
            }
            Deed::Make { recipe, .. } => {
                self.take_bench(cid, at, recipe);
                Before::Ordered
            }
            _ => return,
        };
        self.handwork = Some(HandWork {
            at,
            deed,
            before,
            progress: left,
            going: true,
        });
    }

    fn take_dig(&mut self, cid: CitizenId, at: Pos, kind: DigKind, left: u32) -> Before {
        let before = match self.job_at.get(&at) {
            None => {
                self.add_job(at, DigOrder::new(kind));
                Before::None
            }
            Some(&id) if self.jobs.get(id).expect("live").blueprint => {
                self.edit_jobs(Area::single(at), |job| job.blueprint = false);
                Before::Plan
            }
            Some(_) => Before::Ordered,
        };
        let id = self.job_at[&at];
        if let Some(other) = self.jobs.get(id).expect("live").worker {
            self.abandon(other);
        }
        self.count_open(id, -1);
        let job = self.jobs.get_mut(id).expect("live");
        job.worker = Some(cid);
        job.progress = job.progress.max(left);
        self.citizens.get_mut(cid).expect("live").job = Some(id);
        before
    }

    fn take_fell(&mut self, cid: CitizenId, at: Pos, left: u32) -> Before {
        let marked = self.felling_ordered(at);
        if !marked {
            self.mark_trees(Area::single(at), true);
        }
        let other = match self.trees.get(&at) {
            Some(tree) => tree.feller,
            None => self.orchard[&at],
        };
        if let Some(other) = other {
            self.abandon(other);
        }
        match self.trees.get_mut(&at) {
            Some(tree) => tree.feller = Some(cid),
            None => {
                self.orchard.insert(at, Some(cid));
            }
        }
        self.citizens.get_mut(cid).expect("live").fell = Some(Fell {
            tree: at,
            progress: left,
        });
        if marked {
            Before::Ordered
        } else {
            Before::None
        }
    }

    fn felling_ordered(&self, base: Pos) -> bool {
        self.trees.get(&base).is_some_and(|t| t.marked) || self.orchard.contains_key(&base)
    }

    /// How far the citizen has got with `w`, if they are still at it.
    fn hand_progress(&self, cid: CitizenId, w: HandWork) -> Option<u32> {
        let c = self.citizens.get(cid)?;
        match w.deed {
            Deed::Dig(_) => self
                .jobs
                .get(c.job?)
                .filter(|j| j.target == w.at)
                .map(|j| j.progress),
            Deed::Fell => c.fell.filter(|f| f.tree == w.at).map(|f| f.progress),
            Deed::Make { .. } => {
                c.craft.filter(|k| k.shop == w.at)?;
                Some(self.workshops.get(&w.at)?.progress)
            }
            _ => {
                c.build.filter(|b| b.site == w.at)?;
                Some(self.sites.get(&w.at)?.progress)
            }
        }
    }

    /// The played citizen stops working where they are.
    pub(super) fn let_go(&mut self) {
        if self.handwork.is_some_and(|w| w.going)
            && let Some(cid) = self.played()
        {
            // They may be in the middle of a step.
            let path = std::mem::take(&mut self.citizens.get_mut(cid).expect("live").path);
            self.abandon(cid);
            self.citizens.get_mut(cid).expect("live").path = path;
        }
        self.put_by(true);
    }

    /// Notes how far the work by hand has come. Once the citizen is no
    /// longer at it, an order that was not there before goes again.
    pub(super) fn settle_handwork(&mut self) {
        self.put_by(false);
    }

    fn put_by(&mut self, stopped: bool) {
        let Some(mut w) = self.handwork.filter(|w| w.going) else {
            return;
        };
        if let Some(cid) = self.played()
            && let Some(progress) = self.hand_progress(cid, w)
        {
            w.progress = progress;
            self.handwork = Some(w);
            return;
        }
        if let Deed::Make { recipe, on } = w.deed {
            self.leave_bench(w.at);
            self.handwork = None;
            if on
                && !stopped
                && let Some(cid) = self.played()
                && self.can_make(w.at, recipe).is_ok()
            {
                self.set_to_work(cid, w.at, w.deed);
            } else if self.workshops.get(&w.at).is_some_and(|s| s.held > 0) {
                w.going = false;
                self.handwork = Some(w);
            }
            return;
        }
        let waits = match w.deed {
            Deed::Dig(_) => self.job_at.contains_key(&w.at),
            Deed::Fell => self.felling_ordered(w.at),
            _ => self.sites.contains_key(&w.at),
        };
        if !waits {
            self.handwork = None;
            return;
        }
        w.going = false;
        self.handwork = Some(w);
        match (w.before, w.deed) {
            (Before::Ordered, _) => {}
            (Before::Plan, _) => self.edit_jobs(Area::single(w.at), |job| job.blueprint = true),
            (Before::None, Deed::Fell) => self.mark_trees(Area::single(w.at), false),
            (Before::None, _) => self.cancel(Area::single(w.at)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BUILD_TICKS, DIG_TICKS, Deed, FELL_TICKS, Load};
    use crate::world::plants::{Plant, PlantKind};
    use crate::world::testkit::{Z, citizen, hall};
    use crate::world::{Furniture, World};
    use crate::{
        Area, CitizenId, Command, DigKind, DigOrder, ItemKind, LifeStage, Pos, Quality, Register,
        Shape, Tile, material,
    };

    const DIG: Deed = Deed::Dig(DigKind::Floor);

    fn at(x: i32, y: i32) -> Pos {
        Pos::new(x, y, Z)
    }

    fn give(w: &mut World, command: Command) {
        w.submit(command);
        w.apply_pending();
        assert_eq!(w.check_invariants(), Ok(()));
    }

    fn act(w: &mut World, at: Pos, deed: Deed) {
        give(w, Command::Do { at, deed });
    }

    fn steps(w: &mut World, n: u32) {
        for _ in 0..n {
            w.step();
            assert_eq!(w.check_invariants(), Ok(()), "tick {}", w.tick());
        }
    }

    fn until(w: &mut World, most: u32, done: impl Fn(&World) -> bool) {
        for _ in 0..most {
            if done(w) {
                return;
            }
            steps(w, 1);
        }
        assert!(done(w), "not in {most} ticks");
    }

    fn put(w: &mut World, p: Pos, m: crate::MaterialId, shape: Shape) {
        w.map.set(p, Tile::new(m, shape).with_revealed(true));
        w.reach.rebuild(&w.map);
    }

    /// A hall with someone played at (5, 5), holding `tool`, and a wall at
    /// (6, 5).
    fn played(tool: Option<ItemKind>) -> (World, CitizenId) {
        let mut w = hall();
        put(&mut w, at(6, 5), material::STONE, Shape::Wall);
        let c = citizen(&mut w, 5, 5);
        give(&mut w, Command::Play { citizen: Some(c) });
        if let Some(kind) = tool {
            w.make_item_capped(at(5, 5), kind, material::STONE, 0, None, Quality::Plain);
            act(&mut w, at(5, 5), Deed::Take);
        }
        (w, c)
    }

    fn shape(w: &World, p: Pos) -> Shape {
        w.map.get(p).expect("inside").shape()
    }

    fn order(w: &mut World, p: Pos, blueprint: bool) {
        let order = DigOrder::new(DigKind::Floor).blueprint(blueprint);
        let area = Area::single(p);
        give(w, Command::Designate { area, order });
    }

    fn ordered(w: &World, p: Pos) -> Option<bool> {
        let &id = w.job_at.get(&p)?;
        Some(!w.jobs.get(id).expect("live").blueprint)
    }

    #[test]
    fn a_wall_is_dug_with_no_order_for_it() {
        let (mut w, c) = played(Some(ItemKind::Pick));
        let wall = at(6, 5);
        assert_eq!(w.first_deed(wall), Some(DIG));
        assert_eq!(w.at_work(), None);
        act(&mut w, wall, DIG);
        steps(&mut w, 5);
        let (p, deed, far) = w.at_work().expect("digging");
        assert_eq!((p, deed), (wall, DIG));
        assert!(far > 0.0 && far < 1.0, "{far}");
        until(&mut w, 3 * DIG_TICKS, |w| shape(w, wall) == Shape::Floor);
        assert_eq!(w.at_work(), None);
        assert_eq!(w.handwork.map(|_| ()), None, "nothing left to go back to");
        assert_eq!(w.citizens.get(c).expect("live").pos, at(5, 5));
        assert!(w.piles.get(&wall).is_some_and(|p| p.amount > 0), "stone");
    }

    #[test]
    fn letting_go_takes_the_order_back_and_keeps_what_is_done() {
        let (mut w, _) = played(Some(ItemKind::Pick));
        let wall = at(6, 5);
        act(&mut w, wall, DIG);
        steps(&mut w, 8);
        let far = w.at_work().expect("digging").2;
        give(&mut w, Command::LetGo);
        assert_eq!(w.at_work(), None);
        assert_eq!(ordered(&w, wall), None);
        steps(&mut w, 40);
        assert_eq!(shape(&w, wall), Shape::Wall);
        act(&mut w, wall, DIG);
        assert_eq!(w.at_work().expect("again").2, far);
        // Asked for again while at it changes nothing.
        steps(&mut w, 1);
        let further = w.at_work().expect("digging").2;
        act(&mut w, wall, DIG);
        assert_eq!(w.at_work().expect("digging").2, further);
    }

    #[test]
    fn an_order_stays_and_a_plan_goes_back_to_one() {
        for blueprint in [false, true] {
            let (mut w, _) = played(Some(ItemKind::Pick));
            let wall = at(6, 5);
            order(&mut w, wall, blueprint);
            act(&mut w, wall, DIG);
            assert_eq!(ordered(&w, wall), Some(true));
            steps(&mut w, 3);
            give(&mut w, Command::LetGo);
            assert_eq!(ordered(&w, wall), Some(!blueprint));
            act(&mut w, wall, DIG);
            until(&mut w, 3 * DIG_TICKS, |w| shape(w, wall) == Shape::Floor);
            assert_eq!(ordered(&w, wall), None);
        }
    }

    #[test]
    fn the_player_takes_the_place_of_another_digger() {
        let (mut w, _) = played(Some(ItemKind::Pick));
        let wall = at(6, 5);
        let other = citizen(&mut w, 7, 5);
        w.equip(other, ItemKind::Pick);
        order(&mut w, wall, false);
        let dug = |w: &World| {
            let id = w.job_at.get(&wall)?;
            w.jobs.get(*id).filter(|j| j.progress > 2)?.worker
        };
        until(&mut w, 200, |w| dug(w) == Some(other));
        act(&mut w, wall, DIG);
        assert_eq!(w.citizens.get(other).expect("live").job, None);
        steps(&mut w, 2);
        assert!(w.at_work().is_some());
    }

    #[test]
    fn walking_off_changing_hands_and_leaving_all_stop_it() {
        type Stop = fn(&mut World);
        let stops: [Stop; 3] = [
            |w| give(w, Command::Walk { to: at(3, 5) }),
            |w| give(w, Command::HoldSlot { slot: 4 }),
            |w| give(w, Command::LiveOn),
        ];
        for stop in stops {
            let (mut w, _) = played(Some(ItemKind::Pick));
            act(&mut w, at(6, 5), DIG);
            steps(&mut w, 3);
            stop(&mut w);
            until(&mut w, 60, |w| w.at_work().is_none());
            assert_eq!(ordered(&w, at(6, 5)), None);
            assert_eq!(shape(&w, at(6, 5)), Shape::Wall);
        }
    }

    #[test]
    fn digging_takes_a_pick_and_hands_that_may_mine() {
        let (w, _) = played(None);
        assert_eq!(w.deeds(at(6, 5)), []);
        let (w, _) = played(Some(ItemKind::Axe));
        assert_eq!(w.deeds(at(6, 5)), []);
        let (mut w, c) = played(Some(ItemKind::Pick));
        assert!(!w.deeds(at(6, 5)).is_empty());
        w.people = Register::lineage(7, 6);
        w.people.year = w.people.get(0).born + 8;
        w.citizens.get_mut(c).expect("live").person = Some(0);
        assert_eq!(w.stage_of(c), LifeStage::Child);
        assert_eq!(w.deeds(at(6, 5)), []);
    }

    #[test]
    fn a_click_tears_nothing_up_that_nobody_ordered() {
        let (mut w, _) = played(Some(ItemKind::Pick));
        let floor = at(5, 6);
        let (stair, channel) = (Deed::Dig(DigKind::Stair), Deed::Dig(DigKind::Channel));
        let asked = w.deeds(floor);
        assert!(asked.contains(&stair) && asked.contains(&channel));
        assert_eq!(w.first_deed(floor), None);
        // Nor a wall people raised, or the bed in the way.
        let wall = Tile::new(material::BLOCK, Shape::Wall).with_revealed(true);
        w.map.set(at(4, 5), wall.with_built(true));
        w.reach.rebuild(&w.map);
        assert_eq!(w.deeds(at(4, 5)), [Deed::Dig(DigKind::Deconstruct)]);
        assert_eq!(w.first_deed(at(4, 5)), None);
        let (area, furniture) = (Area::single(at(5, 4)), Furniture::Table);
        give(&mut w, Command::PlaceFurniture { area, furniture });
        assert!(w.deeds(at(5, 4)).contains(&Deed::Dig(DigKind::Deconstruct)));
        assert_eq!(w.first_deed(at(5, 4)), None);
        let order = DigOrder::new(DigKind::Stair);
        let area = Area::single(floor);
        give(&mut w, Command::Designate { area, order });
        assert_eq!(w.first_deed(floor), Some(stair));
        act(&mut w, floor, stair);
        until(&mut w, 3 * DIG_TICKS, |w| shape(w, floor) == Shape::Stair);
    }

    #[test]
    fn a_tree_is_felled_from_beside_it() {
        for fruit in [false, true] {
            let (mut w, _) = played(Some(ItemKind::Axe));
            let tree = at(5, 6);
            put(&mut w, tree, material::SOIL, Shape::Floor);
            for z in Z + 1..w.map.size().2 {
                put(&mut w, Pos::new(5, 6, z), material::AIR, Shape::Open);
            }
            if fruit {
                let kind = PlantKind::Pear;
                let plant = Plant {
                    kind,
                    age: kind.grown_at(),
                    rest: 1,
                    ripe: false,
                    picker: None,
                };
                w.plants.insert(tree, plant);
            } else {
                give(
                    &mut w,
                    Command::PlantTree {
                        at: tree,
                        grown: true,
                    },
                );
            }
            assert_eq!(w.standing_at(tree), Some(tree), "fruit {fruit}");
            assert_eq!(w.first_deed(tree), Some(Deed::Fell));
            act(&mut w, tree, Deed::Fell);
            steps(&mut w, 10);
            let far = w.at_work().expect("chopping").2;
            assert!(far > 0.0 && far < 1.0);
            give(&mut w, Command::LetGo);
            assert!(!w.felling_ordered(tree), "the mark went with it");
            act(&mut w, tree, Deed::Fell);
            assert_eq!(w.at_work().expect("again").2, far);
            until(&mut w, 3 * FELL_TICKS, |w| w.standing_at(tree).is_none());
            assert_eq!(w.at_work(), None);
            assert!(w.piles.contains_key(&tree), "wood lies there");
        }
    }

    #[test]
    fn a_wall_is_built_of_what_the_player_brings() {
        let (mut w, _) = played(None);
        let site = at(5, 6);
        let area = Area::single(site);
        let material = None;
        give(&mut w, Command::PlanWall { area, material });
        assert_eq!(w.deeds(site), [], "nothing to build it of");
        w.add_goods(at(4, 5), material::BLOCK, 3);
        act(&mut w, at(4, 5), Deed::TakeLoad);
        assert_eq!(w.first_deed(site), Some(Deed::Bring));
        act(&mut w, site, Deed::Bring);
        let one = w.sites[&site].brought();
        assert!(one > 0);
        let left = w.bag().expect("played").slots[0];
        assert!(matches!(left, Some(Load::Goods { amount, .. }) if amount == 3 - one));
        assert_eq!(w.deeds(site), [Deed::Build]);
        act(&mut w, site, Deed::Build);
        steps(&mut w, 5);
        assert!(w.at_work().is_some());
        give(&mut w, Command::LetGo);
        assert!(w.sites.contains_key(&site), "the plan stays");
        act(&mut w, site, Deed::Build);
        until(&mut w, 3 * BUILD_TICKS, |w| shape(w, site) == Shape::Wall);
        assert_eq!(w.at_work(), None);
    }

    #[test]
    fn a_made_piece_is_brought_to_its_plan() {
        let (mut w, _) = played(None);
        let site = at(5, 6);
        let (area, furniture) = (Area::single(site), Furniture::Bed);
        give(&mut w, Command::PlanFurniture { area, furniture });
        let kind = w.sites[&site].wanted_item().expect("made first");
        let item = w.make_item_capped(at(4, 5), kind, material::WOOD, 0, None, Quality::Plain);
        act(&mut w, at(4, 5), Deed::Take);
        act(&mut w, site, Deed::Bring);
        assert_eq!(w.sites[&site].item, Some(item));
        assert_eq!(w.in_hand(), None);
        act(&mut w, site, Deed::Build);
        until(&mut w, 3 * BUILD_TICKS, |w| {
            w.furniture().get(&site) == Some(&furniture)
        });
    }
}
