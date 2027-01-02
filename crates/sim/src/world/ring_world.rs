//! The First Star in the wider world (see 05). Realms hear, by rumour, that the
//! colony holds it, and want it: one that stands well with the colony
//! sends an envoy to ask for it, and one that was refused, or stands
//! badly, sends thieves and armies. The ring comes to the colony only by
//! play: a squad recovers it from where it lies, or a founder who held it
//! in history carries it in. It leaves by gift, by theft or in the hands
//! of raiders, and the realm that gets it gives it to its ruler.

use super::raid::{Loot, RAID_STANDING};
use super::threats::beside;
use super::{Item, ItemKind, Quality, RaiderId, World};
use crate::{
    DAY_TICKS, Event, FactionId, Happened, Home, Knowledge, LifeStage, PersonId, Pos, RingHands,
    Rng, SettlementId, YEAR_TICKS, material,
};

pub(super) const WORLD_PERIOD: u64 = DAY_TICKS;
pub(super) const WORLD_BEAT: u64 = 71;
const WORLD_SALT: u64 = 0x1f83_d9ab_5be0_cd19;
/// Days a realm takes, on average, to hear who holds the ring; three
/// times quicker while someone wears it.
const RUMOUR_DAYS: f32 = 90.0;
/// Daily odds that a realm which wants the ring sends an envoy.
const ENVOY_CHANCE: f32 = 1.0 / 45.0;
/// Days an envoy waits for an answer.
pub const RING_DEMAND_DAYS: u8 = 10;
/// Standing gained by giving the ring and lost by refusing.
pub const GIVE_STANDING: i8 = 10;
pub const REFUSE_STANDING: i8 = 25;
/// Ticks between a thief's tries at a wearer's hand.
const TRY_EVERY: u64 = 20;
/// Odds in a hundred that a scholar carries a rumour of the ring.
const RUMOUR_BOOK_PERCENT: u64 = 50;

/// An envoy at the edge, asking for the First Star.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RingDemand {
    pub realm: FactionId,
    pub from: SettlementId,
    pub envoy: PersonId,
    pub days_left: u8,
}

/// Who has heard that the colony holds the ring, and what they asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RingWord {
    /// Realms that know the colony holds it.
    pub told: Vec<FactionId>,
    /// Realms whose envoy was refused: they take it by force now.
    pub refused: Vec<FactionId>,
    pub demand: Option<RingDemand>,
}

impl World {
    pub fn ring_word(&self) -> &RingWord {
        &self.ring_word
    }

    /// The ring lies lost at `town`, for a squad to bring home.
    pub fn ring_lies_at(&self, town: SettlementId) -> bool {
        self.people.ring_lost && self.people.ring_at == Some(town) && !self.people.ring_colony
    }

    /// The realm knows the colony holds the ring and means to take it by
    /// force: it was refused, or it stands badly.
    pub fn ring_wanted_by(&self, realm: FactionId) -> bool {
        let word = &self.ring_word;
        self.first_star.item.is_some()
            && word.told.contains(&realm)
            && (word.refused.contains(&realm)
                || self.world_map.standing[usize::from(realm)] <= RAID_STANDING)
    }

    /// A founder who held the ring in history carries it in.
    pub(super) fn holder_brings_ring(&mut self, person: Option<PersonId>, at: Pos) {
        let holds = person.is_some()
            && person == self.people.ring
            && !self.people.ring_lost
            && !self.people.ring_colony;
        if holds && self.place_first_star(at).is_some() {
            self.people.ring_colony = true;
            self.weigh_star();
        }
    }

    /// A grown founder, newcomer or citizen who holds lesser rings has them at
    /// hand as magic rings, each with the traits rolled when it was made.
    pub(super) fn holder_brings_lesser_rings(&mut self, person: Option<PersonId>, at: Pos) {
        let Some(person) = person else {
            return;
        };
        let year = self.people.year;
        let grown = self.people.get(person).stage(year) >= LifeStage::Adult;
        if !grown || !self.map.walkable(at) {
            return;
        }
        for i in 0..self.people.rings.len() {
            let was = self.people.rings[i];
            if was.holder() != Some(person) {
                continue;
            }
            let item = self.items.insert(Item {
                kind: ItemKind::MagicRing,
                material: material::GOLD,
                quality: Quality::Masterwork,
                brew: 0,
                maker: None,
                book: None,
                magic: Some(was.magic),
                artifact: None,
                at,
                carrier: None,
            });
            self.place_item(item, at);
            self.people.rings[i].hands = RingHands::Colony(person);
            self.chronicle(Happened::RingCameHome {
                ring: i as u32,
                element: was.element,
                made_for: was.made_for,
                person,
            });
        }
    }

    /// A grown citizen may come to hold a ring while living here, by
    /// inheritance, at a parent's crowning or by coming of age.
    pub(super) fn citizens_take_up_lesser_rings(&mut self) {
        for i in 0..self.people.rings.len() {
            let Some(holder) = self.people.rings[i].holder() else {
                continue;
            };
            let at = (self.citizens.iter())
                .find(|(_, c)| c.person == Some(holder))
                .map(|(_, c)| c.pos);
            if let Some(at) = at {
                self.holder_brings_lesser_rings(Some(holder), at);
            }
        }
    }

    /// A squad that won back the ring from `town` sets it down at home.
    pub(super) fn bring_ring_home(&mut self, town: SettlementId, at: Pos) {
        if !self.ring_lies_at(town) || self.place_first_star(at).is_none() {
            return;
        }
        self.people.ring_lost = false;
        self.people.ring_at = None;
        self.people.ring_colony = true;
        self.ring_news(Happened::RingRecovered { place: town });
        self.weigh_star();
    }

    /// Writes the happening and tells the news.
    fn ring_news(&mut self, what: Happened) {
        self.chronicle(what);
        let entry = self.people.history.entries().len() as u32 - 1;
        self.events.push(Event::WorldNews { entry });
    }

    /// Once a day: word of the ring spreads, and an envoy may come.
    pub(super) fn run_ring_world(&mut self) {
        if self.lost || self.first_star.item.is_none() {
            self.ring_word = RingWord::default();
            return;
        }
        self.spread_ring_word();
        self.age_ring_demand();
        self.send_ring_envoy();
    }

    fn realm_reaches(&self, realm: FactionId) -> bool {
        let map = &self.world_map;
        map.factions[usize::from(realm)]
            .towns
            .iter()
            .any(|&t| map.days_away[usize::from(t)].is_some() && map.knows_of_colony(t))
    }

    fn spread_ring_word(&mut self) {
        let worn = if self.first_star.wearer.is_some() {
            3.0
        } else {
            1.0
        };
        for realm in 0..self.world_map.factions.len() as FactionId {
            let faction = &self.world_map.factions[usize::from(realm)];
            if self.ring_word.told.contains(&realm)
                || faction.is_warren()
                || !self.realm_reaches(realm)
            {
                continue;
            }
            let mut rng = Rng::mixed(self.tick ^ WORLD_SALT ^ u64::from(realm));
            if rng.chance(worn / RUMOUR_DAYS) {
                self.ring_word.told.push(realm);
                self.ring_news(Happened::RingRumour { realm });
            }
        }
    }

    fn age_ring_demand(&mut self) {
        let Some(demand) = self.ring_word.demand.as_mut() else {
            return;
        };
        demand.days_left = demand.days_left.saturating_sub(1);
        if demand.days_left == 0 {
            self.answer_ring_demand(false);
        }
    }

    /// A realm that wants the ring and has no quarrel with the colony
    /// sends an envoy to ask for it.
    fn send_ring_envoy(&mut self) {
        if self.ring_word.demand.is_some() || self.tick < YEAR_TICKS || self.raid_out() {
            return;
        }
        let map = &self.world_map;
        let asking: Vec<FactionId> = self
            .ring_word
            .told
            .iter()
            .copied()
            .filter(|&f| {
                !self.ring_word.refused.contains(&f)
                    && map.standing[usize::from(f)] > RAID_STANDING
                    && !map.declared(f)
                    && map.war_with(f).is_none()
            })
            .collect();
        for realm in asking {
            let mut rng = Rng::mixed(self.tick ^ WORLD_SALT ^ 0xe7 ^ u64::from(realm));
            if !rng.chance(ENVOY_CHANCE) {
                continue;
            }
            let map = &self.world_map;
            let from = map.factions[usize::from(realm)]
                .towns
                .iter()
                .copied()
                .filter(|&t| map.knows_of_colony(t))
                .filter_map(|t| Some((map.days_away[usize::from(t)]?, t)))
                .min();
            let envoy = from.and_then(|(_, t)| {
                self.people
                    .adults_at(Home::Town(t))
                    .first()
                    .map(|&e| (t, e))
            });
            let Some((from, envoy)) = envoy else { continue };
            self.ring_word.demand = Some(RingDemand {
                realm,
                from,
                envoy,
                days_left: RING_DEMAND_DAYS,
            });
            self.events.push(Event::RingDemanded { realm, from });
            return;
        }
    }

    /// The colony gives the ring to the waiting envoy, or refuses. A
    /// refusal sours the realm, and it comes for the ring by force.
    pub(super) fn answer_ring_demand(&mut self, give: bool) {
        let Some(demand) = self.ring_word.demand.take() else {
            return;
        };
        let realm = demand.realm;
        self.chronicle(Happened::RingAnswered { realm, gave: give });
        let standing = &mut self.world_map.standing[usize::from(realm)];
        if give {
            *standing = standing.saturating_add(GIVE_STANDING).min(100);
            if let Some(wearer) = self.first_star.wearer {
                self.force_off_ring(wearer);
            }
            self.ring_leaves(demand.from, demand.envoy);
            self.weigh_star();
        } else {
            *standing = standing.saturating_sub(REFUSE_STANDING).max(-100);
            self.ring_word.refused.push(realm);
        }
    }

    /// The ring passes to the realm of `from`: its ruler holds it from now.
    pub(super) fn ring_leaves(&mut self, from: SettlementId, by: PersonId) {
        let realm = self.world_map.settlements[usize::from(from)].faction;
        if let Some(item) = self.first_star.item.take() {
            self.lift_item(item);
            self.items.remove(item);
        }
        let ruler = self.world_map.factions[usize::from(realm)]
            .ruler
            .filter(|&r| self.people.get(r).alive());
        self.people.ring = Some(ruler.unwrap_or(by));
        self.people.ring_lost = false;
        self.people.ring_at = None;
        self.people.ring_colony = false;
        self.ring_word = RingWord::default();
    }

    /// A raider who carries the ring out of the colony has stolen it.
    pub(super) fn ring_stolen(&mut self, from: SettlementId, by: PersonId) {
        let realm = self.world_map.settlements[usize::from(from)].faction;
        self.ring_leaves(from, by);
        self.ring_news(Happened::RingStolen { realm, by });
        self.weigh_star();
    }

    /// Where a raider of a band that wants the ring should go: the wearer
    /// (true) or the ring where it lies.
    pub(super) fn raider_ring_goal(&self, id: RaiderId) -> Option<(Pos, bool)> {
        let band = self.raiders.get(id)?.band;
        let from = self.bands.iter().find(|b| b.party == band)?.from;
        let realm = self.world_map.settlements[usize::from(from)].faction;
        if !self.ring_wanted_by(realm) {
            return None;
        }
        self.ring_spot()
    }

    /// Where the ring is: at the wearer's side (true) or where it lies.
    fn ring_spot(&self) -> Option<(Pos, bool)> {
        let item = self.first_star.item?;
        match self.first_star.wearer {
            Some(w) => Some((self.citizens.get(w)?.pos, true)),
            None => Some((self.items.get(item)?.at, false)),
        }
    }

    /// A raider who stands on the ring they came for takes it.
    pub(super) fn raider_takes_ring(&mut self, id: RaiderId) -> bool {
        let Some((at, false)) = self.raider_ring_goal(id) else {
            return false;
        };
        if self.raiders.get(id).expect("live").pos != at {
            return false;
        }
        self.ring_into_loot(id);
        true
    }

    /// The raider carries the ring and makes for the edge.
    pub(super) fn ring_into_loot(&mut self, id: RaiderId) {
        let Some(item) = self.first_star.item.take() else {
            return;
        };
        self.lift_item(item);
        self.items.remove(item);
        let r = self.raiders.get_mut(id).expect("live");
        r.loot = Some(Loot::FirstStar);
        r.leaving = true;
        r.path.clear();
    }

    /// What a ring thief does: walk to the wearer or the ring, then take
    /// it, from the hand with a roll for the grip, and run. A failed
    /// snatch shows them.
    pub(super) fn ring_thief_hunt(&mut self, id: RaiderId) {
        let i = self.band_index(id);
        let Some((goal, worn)) = self.ring_spot() else {
            self.sneak_retreat(i);
            return;
        };
        let pos = self.raiders.get(id).expect("live").pos;
        let near = if worn { beside(pos, goal) } else { pos == goal };
        if near {
            self.ring_thief_takes(id, i, pos);
            return;
        }
        if !self.raiders.get(id).expect("live").path.is_empty() {
            return;
        }
        let mut path = Vec::new();
        let found = self
            .search
            .best(&self.map, pos, &mut path, 0, |p| {
                (p == goal).then_some((0, ()))
            })
            .is_some();
        if !found {
            self.sneak_retreat(i);
            return;
        }
        if worn && !path.is_empty() {
            path.remove(0);
        }
        self.raiders.get_mut(id).expect("live").path = path;
    }

    fn ring_thief_takes(&mut self, id: RaiderId, band: usize, pos: Pos) {
        let Some(wearer) = self.first_star.wearer else {
            self.ring_into_loot(id);
            self.sneak_retreat(band);
            return;
        };
        if !self.tick.is_multiple_of(TRY_EVERY) {
            return;
        }
        let mut rng = Rng::mixed(self.tick ^ WORLD_SALT ^ u64::from(id.index()));
        if rng.next_u64() % 100 < self.snatch_percent(wearer) {
            self.force_off_ring(wearer);
            self.ring_into_loot(id);
            self.sneak_retreat(band);
        } else if self.bands[band].hidden() {
            self.reveal(band, pos, 0);
        }
    }

    /// A scholar may carry word of where the ring lies or who holds it:
    /// the latest entry of the history that says so, if the colony has
    /// not read it.
    pub(super) fn ring_rumour_offer(&self, rng: &mut Rng) -> Option<Knowledge> {
        if self.people.ring_colony || rng.next_u64() % 100 >= RUMOUR_BOOK_PERCENT {
            return None;
        }
        let known = self.colony_known();
        let at = self
            .people
            .history
            .entries()
            .iter()
            .rposition(|e| e.what.tells_ring_place())?;
        let what = Knowledge::History(at as u32);
        let read = known.learned_from_books.iter().any(|(_, k)| *k == what);
        (!read).then_some(what)
    }

    pub(super) fn hash_ring_world(&self, h: &mut super::Fnv) {
        let word = &self.ring_word;
        for &f in word.told.iter().chain(&word.refused) {
            h.write(u64::from(f));
        }
        h.write(word.told.len() as u64);
        if let Some(d) = word.demand {
            h.write(u64::from(d.realm));
            h.write(u64::from(d.from));
            h.write(u64::from(d.envoy));
            h.write(u64::from(d.days_left));
        }
    }
}
