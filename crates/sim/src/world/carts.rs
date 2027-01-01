//! Lifts and minecarts. A lift is a column of lift tiles, one on the
//! floor of each level; with power at a tile it is marked running, and
//! citizens then step between running lift tiles above and below each
//! other (see [`crate::path`]), spending [`LIFT_TICKS`] a level. Nobody
//! waits for a turn: the cost is all a lift asks of a walker.
//!
//! A cart holds up to [`CART_CAPACITY`] units and rolls along track
//! tiles. Motor track moves it on power; plain track and stops need a
//! citizen pushing, sent as a screw pump's cranker is. A hauler
//! standing at a cart whose track ends at a stop beside the haul's
//! stockpile loads the haul into it (see [`World::lay_on_cart`]). At the
//! stop the cart unloads into the stockpile and rolls back to where the
//! track begins. A cart rides a running lift to the first other level
//! with track beside the shaft. Citizens never ride. A moving cart hurts
//! the raiders on the tile it rolls onto, and never anyone else.

use std::collections::BTreeSet;

use super::belts::BELT_SIDES;
use super::{CitizenId, Furniture, Haul, World};
use crate::{BodyPart, Map, MaterialId, Pos, Wound, material};

/// What placing a cart takes from the stockpiles; removing it gives this back.
const CART_COST: &[(MaterialId, u16)] = &[(material::WOOD, 2), (material::METAL, 1)];

/// Whether stepping from `from` to `to` rides a lift up or down a level.
pub(super) fn is_lift_step(map: &Map, from: Pos, to: Pos) -> bool {
    to.z != from.z && to.x == from.x && to.y == from.y && map.get(to).is_some_and(|t| t.lift())
}

/// Units one cart holds.
pub const CART_CAPACITY: u16 = 10;
/// Power a lift tile takes.
pub const LIFT_UNITS: u32 = 3;
/// Power a motor track tile takes.
pub const MOTOR_TRACK_UNITS: u32 = 2;
/// Ticks a lift takes to carry a walker or a cart one level.
pub const LIFT_TICKS: u32 = 20;
/// Progress, in hundredths of a tile, that moves a cart on.
const STEP: u16 = 1000;
/// Progress a cart on a lift needs to move one level.
const LIFT_STEP: u16 = (LIFT_TICKS * 100) as u16;
/// Speed of a cart a citizen pushes, in percent.
const PUSH_PERCENT: u16 = 50;
/// Ticks between looks for carts that want a pusher.
const PUSH_PERIOD: u64 = 10;
/// Tiles of track followed looking for a stop.
const ROUTE_REACH: usize = 64;
/// The heading of a cart that has not moved yet.
const NO_HEADING: u8 = 4;
/// Damage a cart does to a raider it rolls onto, as a trap does.
const CART_DAMAGE: u8 = super::TRAP_DAMAGE;

/// A minecart. Empty carts have no material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Cart {
    pub material: MaterialId,
    pub amount: u16,
    /// Index into [`BELT_SIDES`] of the way it last moved, 4 before it has.
    pub heading: u8,
    /// Hundredths of a tile (or a level) moved towards the next one.
    pub progress: u16,
    /// Empty and rolling back to where the track begins.
    pub returning: bool,
    /// The level it got on a lift at, so it rides to another.
    pub entry_z: i32,
}

/// What the inspect page reads of a track or lift tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CartInfo {
    pub load: Option<(MaterialId, u16)>,
    pub why: &'static str,
}

enum Step {
    Go(Pos, u8),
    Blocked,
    End,
}

fn is_track(piece: Option<&Furniture>) -> bool {
    matches!(
        piece,
        Some(Furniture::Track | Furniture::MotorTrack | Furniture::TrackStop)
    )
}

impl World {
    pub fn carts(&self) -> &std::collections::BTreeMap<Pos, Cart> {
        &self.carts
    }

    /// What the track, stop or lift at `at` carries and why it waits.
    pub fn cart_info(&self, at: Pos) -> Option<CartInfo> {
        let piece = self.furniture.get(&at)?;
        if !(is_track(Some(piece)) || *piece == Furniture::Lift) {
            return None;
        }
        let Some(cart) = self.carts.get(&at) else {
            return Some(CartInfo {
                load: None,
                why: "",
            });
        };
        let load = (cart.amount > 0).then_some((cart.material, cart.amount));
        let why = if *piece == Furniture::Lift && !self.map.get(at).is_some_and(|t| t.lift()) {
            "Lift has no power"
        } else if *piece == Furniture::TrackStop && cart.amount > 0 {
            "Stockpile is full"
        } else if self.cart_needs_push(at, cart) && !self.cart_pushed(at) {
            "Waiting for a pusher"
        } else if *piece == Furniture::MotorTrack && self.power_ratio(at) == 0 {
            "No power"
        } else {
            ""
        };
        Some(CartInfo { load, why })
    }

    /// Sets a cart on the track at `at`, or takes the one there away.
    pub(super) fn place_cart(&mut self, at: Pos, on: bool) {
        if !on {
            self.drop_cart(at);
            return;
        }
        if !is_track(self.furniture.get(&at)) || self.carts.contains_key(&at) {
            return;
        }
        if !self.can_afford_cart(CART_COST) {
            return;
        }
        for &(material, n) in CART_COST {
            self.take_goods(material, n);
        }
        self.goods_version += 1;
        let cart = Cart {
            material: 0,
            amount: 0,
            heading: NO_HEADING,
            progress: 0,
            returning: false,
            entry_z: at.z,
        };
        self.carts.insert(at, cart);
    }

    /// Whether stockpiles hold these goods, not counting what is reserved.
    fn can_afford_cart(&self, cost: &[(MaterialId, u16)]) -> bool {
        cost.iter().all(|&(material, n)| {
            let free: u32 = self
                .piles
                .values()
                .filter(|p| material::matches(material, p.material))
                .map(|p| u32::from(p.amount.saturating_sub(p.reserved)))
                .sum();
            free >= u32::from(n)
        })
    }

    /// Gives a removed cart's goods and its cost back to the ground.
    fn drop_cart(&mut self, at: Pos) {
        let Some(cart) = self.carts.remove(&at) else {
            return;
        };
        if cart.amount > 0 {
            self.drop_goods(at, cart.material, cart.amount);
        }
        for &(material, n) in CART_COST {
            self.drop_goods(at, material, n);
        }
    }

    /// A lift or track tile was removed: the lift stops joining levels
    /// and a cart on it is gone.
    pub(super) fn drop_lift_or_cart(&mut self, at: Pos) {
        self.drop_cart(at);
        if self.map.get(at).is_some_and(|t| t.lift()) {
            let tile = self.map.get(at).expect("checked").with_lift(false);
            self.map.set(at, tile);
            self.reach.rebuild(&self.map);
        }
    }

    /// Carts sit on track or lift tiles.
    pub(super) fn carts_consistent(&self) -> Result<(), Pos> {
        let bad = self.carts.keys().copied().find(|p| {
            let piece = self.furniture.get(p);
            !is_track(piece) && piece != Some(&Furniture::Lift)
        });
        bad.map_or(Ok(()), Err)
    }

    /// Marks lift tiles with power as running, and the rest as not.
    fn run_lifts(&mut self) {
        let changes: Vec<(Pos, bool)> = self
            .furniture
            .iter()
            .filter(|(_, f)| **f == Furniture::Lift)
            .filter_map(|(&p, _)| {
                let want = self.power_ratio(p) > 0;
                let tile = self.map.get(p)?;
                (tile.lift() != want).then_some((p, want))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        for (p, on) in changes {
            let tile = self.map.get(p).expect("checked").with_lift(on);
            self.map.set(p, tile);
        }
        self.reach.rebuild(&self.map);
    }

    /// Moves lifts and carts along.
    pub(super) fn run_carts(&mut self) {
        if self.tick % super::power::POWER_PERIOD == 5 {
            self.run_lifts();
        }
        if self.carts.is_empty() {
            return;
        }
        let tiles: Vec<Pos> = self.carts.keys().copied().collect();
        for p in tiles {
            let Some(cart) = self.carts.get(&p).copied() else {
                continue;
            };
            if self.furniture.get(&p) == Some(&Furniture::Lift) {
                self.ride_lift(p, cart);
            } else {
                self.roll_cart(p, cart);
            }
        }
        if self.tick % PUSH_PERIOD == 3 {
            self.send_pushers();
        }
    }

    /// Whether a cart at `at` has somewhere to go and wants moving by
    /// hand.
    fn cart_needs_push(&self, at: Pos, cart: &Cart) -> bool {
        match self.furniture.get(&at) {
            Some(Furniture::Track) => cart.amount > 0 || cart.returning,
            Some(Furniture::TrackStop) => cart.returning,
            _ => false,
        }
    }

    /// Whether a citizen stands at the cart at `at`, pushing it.
    fn cart_pushed(&self, at: Pos) -> bool {
        self.citizens.iter().any(|(_, c)| {
            c.pos == at && c.path.is_empty() && c.crew.is_some_and(|k| k.engine == at)
        })
    }

    fn send_pushers(&mut self) {
        let wanting: Vec<Pos> = self
            .carts
            .iter()
            .filter(|&(&p, c)| self.cart_needs_push(p, c))
            .map(|(&p, _)| p)
            .collect();
        for at in wanting {
            self.send_cranker(at);
        }
    }

    /// Whether `engine` is a tile a citizen pushes a cart from.
    pub(super) fn pushes_cart(&self, engine: Pos) -> bool {
        is_track(self.furniture.get(&engine))
    }

    /// One tick of a citizen on their way to or at a cart they push.
    pub(super) fn work_push(&mut self, cid: CitizenId, job: super::engines::Crew) {
        let wanted = self
            .carts
            .get(&job.engine)
            .is_some_and(|c| self.cart_needs_push(job.engine, c));
        if !wanted {
            self.drop_crew(cid);
            return;
        }
        let pos = self.citizens.get(cid).expect("live").pos;
        if pos != job.engine {
            self.walk_to_engine(cid, job);
        }
    }

    fn roll_cart(&mut self, at: Pos, mut cart: Cart) {
        let piece = self.furniture.get(&at).copied();
        if piece == Some(Furniture::TrackStop) && cart.amount > 0 {
            self.unload_cart(at, cart);
            return;
        }
        if cart.amount == 0 && !cart.returning {
            return;
        }
        let percent = match piece {
            Some(Furniture::MotorTrack) => u16::from(self.power_ratio(at)),
            _ if self.cart_pushed(at) => PUSH_PERCENT,
            _ => 0,
        };
        cart.progress = (cart.progress + percent * 10 / 10).min(STEP);
        if cart.progress < STEP {
            self.carts.insert(at, cart);
            return;
        }
        match self.next_step(at, &cart) {
            Step::Go(to, dir) => self.move_cart(at, to, dir, cart),
            Step::Blocked => {
                cart.progress = 0;
                self.carts.insert(at, cart);
            }
            Step::End => {
                cart.progress = 0;
                if cart.returning {
                    cart.returning = false;
                    cart.heading = NO_HEADING;
                }
                self.carts.insert(at, cart);
            }
        }
    }

    /// Where a cart on the track at `at` goes next: straight on if it
    /// can, else round a bend, never back the way it came.
    fn next_step(&self, at: Pos, cart: &Cart) -> Step {
        let back = (cart.heading < NO_HEADING).then_some(cart.heading ^ 1);
        let first = (cart.heading < NO_HEADING).then_some(cart.heading);
        let order = first
            .into_iter()
            .chain((0..4).filter(|&d| Some(d) != first));
        let mut blocked = false;
        for d in order {
            if Some(d) == back {
                continue;
            }
            let (dx, dy) = BELT_SIDES[usize::from(d)];
            let to = at.offset(dx, dy, 0);
            let piece = self.furniture.get(&to);
            let lift =
                piece == Some(&Furniture::Lift) && self.map.get(to).is_some_and(|t| t.lift());
            if !is_track(piece) && !lift {
                continue;
            }
            if self.carts.contains_key(&to) {
                blocked = true;
            } else {
                return Step::Go(to, d);
            }
        }
        if blocked { Step::Blocked } else { Step::End }
    }

    fn move_cart(&mut self, from: Pos, to: Pos, dir: u8, mut cart: Cart) {
        self.carts.remove(&from);
        cart.progress = 0;
        cart.heading = dir;
        if self.furniture.get(&to) == Some(&Furniture::Lift) {
            cart.entry_z = to.z;
        } else {
            self.hurt_raiders_at(to);
        }
        self.carts.insert(to, cart);
        let pushers: Vec<CitizenId> = self
            .citizens
            .iter()
            .filter(|(_, c)| c.crew.is_some_and(|k| k.engine == from))
            .map(|(id, _)| id)
            .collect();
        for id in pushers {
            let c = self.citizens.get_mut(id).expect("live");
            if let Some(k) = c.crew.as_mut() {
                k.engine = to;
            }
        }
    }

    /// A cart at a stop puts its goods in the stockpile beside it, then
    /// turns back.
    fn unload_cart(&mut self, at: Pos, mut cart: Cart) {
        for (dx, dy) in BELT_SIDES {
            let to = at.offset(dx, dy, 0);
            if cart.amount == 0 || !self.stockpile.contains(&to) {
                continue;
            }
            if let Ok(n) = self.belt_room(at, to, cart.material, cart.amount) {
                self.receive_load(to, cart.material, n);
                cart.amount -= n;
                self.goods_version += 1;
            }
        }
        if cart.amount == 0 {
            cart.returning = true;
            cart.progress = 0;
            if cart.heading < NO_HEADING {
                cart.heading ^= 1;
            }
        }
        self.carts.insert(at, cart);
    }

    /// Carries a cart on a lift one level at a time towards a level with
    /// track beside the shaft, and off onto it.
    fn ride_lift(&mut self, at: Pos, mut cart: Cart) {
        if !self.map.get(at).is_some_and(|t| t.lift()) {
            return;
        }
        cart.progress = (cart.progress + 100).min(LIFT_STEP);
        if cart.progress < LIFT_STEP {
            self.carts.insert(at, cart);
            return;
        }
        cart.progress = 0;
        if at.z != cart.entry_z
            && let Some((to, dir)) = self.lift_exit(at)
        {
            self.move_cart(at, to, dir, cart);
            return;
        }
        let up = at.offset(0, 0, 1);
        let down = at.offset(0, 0, -1);
        let way = match (
            self.lift_way(at, 1, cart.entry_z),
            self.lift_way(at, -1, cart.entry_z),
        ) {
            (Some(u), Some(d)) if d < u => Some(down),
            (Some(_), _) => Some(up),
            (None, Some(_)) => Some(down),
            (None, None) => None,
        };
        match way {
            Some(to)
                if !self.carts.contains_key(&to) && self.map.get(to).is_some_and(|t| t.lift()) =>
            {
                self.carts.remove(&at);
                self.carts.insert(to, cart);
            }
            _ => {
                self.carts.insert(at, cart);
            }
        }
    }

    /// Track beside the lift tile `at` a cart can roll onto, with the
    /// way it goes.
    fn lift_exit(&self, at: Pos) -> Option<(Pos, u8)> {
        (0..4u8).find_map(|d| {
            let (dx, dy) = BELT_SIDES[usize::from(d)];
            let to = at.offset(dx, dy, 0);
            (is_track(self.furniture.get(&to)) && !self.carts.contains_key(&to)).then_some((to, d))
        })
    }

    /// Levels up or down the shaft from `at` to the first lift tile on a
    /// level other than `entry_z` with an exit, if there is one.
    fn lift_way(&self, at: Pos, dz: i32, entry_z: i32) -> Option<i32> {
        (1..)
            .map(|k| at.offset(0, 0, dz * k))
            .take_while(|p| self.furniture.get(p) == Some(&Furniture::Lift))
            .position(|p| p.z != entry_z && self.lift_exit(p).is_some())
            .map(|i| i as i32 + 1)
    }

    /// Runs down the raiders standing on `at`, which breaks and never cuts.
    fn hurt_raiders_at(&mut self, at: Pos) {
        let raiders: Vec<_> = self
            .raiders
            .iter()
            .filter(|(_, r)| r.pos == at)
            .map(|(id, _)| id)
            .collect();
        for id in raiders {
            let band = self.raiders.get(id).expect("live").band;
            self.band_hurt_at(band, &[at]);
            let half = CART_DAMAGE / 2;
            self.wound_raider(id, BodyPart::Leg, Wound::Break, half);
            self.wound_raider(id, BodyPart::Arm, Wound::Break, half);
        }
    }

    /// Lays a hauler's load in an empty cart on or beside the hauler,
    /// whose track ends at a stop beside the stockpile tile the haul was
    /// bound for. Returns whether it did, ending the haul.
    pub(super) fn lay_on_cart(&mut self, cid: CitizenId, haul: &Haul) -> bool {
        if self.carts.is_empty() || haul.amount > CART_CAPACITY {
            return false;
        }
        let at = self.citizens.get(cid).expect("live").pos;
        let starts =
            std::iter::once(at).chain(BELT_SIDES.iter().map(|&(dx, dy)| at.offset(dx, dy, 0)));
        let start = starts.into_iter().find(|q| {
            self.carts.get(q).is_some_and(|c| {
                c.amount == 0
                    && !c.returning
                    && is_track(self.furniture.get(q))
                    && self.track_ends_by(*q, haul.to)
            })
        });
        let Some(start) = start else {
            return false;
        };
        let cart = self.carts.get_mut(&start).expect("found");
        cart.material = haul.material;
        cart.amount = haul.amount;
        if let Some(dest) = self.piles.get_mut(&haul.to) {
            dest.incoming -= haul.amount;
        }
        self.prune(haul.to);
        self.goods_version += 1;
        true
    }

    /// Whether the track from `from` reaches a stop beside `pile`.
    fn track_ends_by(&self, from: Pos, pile: Pos) -> bool {
        let mut seen = BTreeSet::from([from]);
        let mut queue = vec![from];
        let mut i = 0;
        while i < queue.len() && seen.len() <= ROUTE_REACH {
            let p = queue[i];
            i += 1;
            let beside = BELT_SIDES
                .iter()
                .any(|&(dx, dy)| p.offset(dx, dy, 0) == pile);
            if beside && self.furniture.get(&p) == Some(&Furniture::TrackStop) {
                return true;
            }
            for (dx, dy) in BELT_SIDES {
                let n = p.offset(dx, dy, 0);
                if is_track(self.furniture.get(&n)) && seen.insert(n) {
                    queue.push(n);
                }
            }
        }
        false
    }
}
