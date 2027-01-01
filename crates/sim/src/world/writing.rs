//! Writing. A scribe at a scriptorium writes one book at a time from the
//! workshop's queue of write orders, or copies a book already written.
//! The paper, ink, binding or stone are taken from the colony's piles in
//! the bench's region when the book is finished, and the book is laid at
//! the bench. A scribe can only write what the colony knows: the history
//! it has heard, their own best trade, their own god, a place on the map.

use std::collections::BTreeSet;

use super::craft::Craft;
use super::{CitizenId, World};
use crate::book::{BookId, Knowledge, Medium};
use crate::{Folk, Known, Labors, MaterialId, Names, PersonId, Pos, Rng, Subject, material};

/// Ticks a book takes a scribe with no skill.
pub const WRITE_TICKS: u32 = 1200;
/// Orders one scriptorium queues.
pub const WRITE_QUEUE: usize = 8;
/// How far from its bench a bookcase may stand to shelve its books.
const SHELF_REACH: i32 = 8;
const WRITE_SALT: u64 = 0x5be0_cd19_137e_2179;

/// What a book is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum WriteKind {
    History,
    Lore,
    Belief,
    Map,
    /// The spells the scribe knows.
    Spells,
    /// A copy of the book with this place in the registry.
    Copy(BookId),
    /// A copy of the book with this place, written in this folk's tongue.
    Translate(BookId, Folk),
    /// What this person wishes to tell.
    Own(PersonId),
}

/// One book to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct WriteOrder {
    pub kind: WriteKind,
    pub medium: Medium,
}

type Needs = &'static [(&'static [MaterialId], u16)];

const PAGES: &[MaterialId] = &[material::PAPER, material::PARCHMENT];
const SCROLL: Needs = &[(PAGES, 1), (&[material::INK], 1)];
const CODEX: Needs = &[(PAGES, 2), (&[material::INK], 1), (&[material::BINDING], 1)];
const SLAB: Needs = &[(&[material::STONE], 1)];

/// What a book of `medium` is made of: each entry is a count of units of
/// any one of the materials.
pub fn write_needs(medium: Medium) -> Needs {
    match medium {
        Medium::Scroll => SCROLL,
        Medium::Codex => CODEX,
        Medium::Slab => SLAB,
    }
}

/// A labor's name in a book title.
pub fn labor_name(labor: Labors) -> &'static str {
    match labor {
        Labors::MINING => "Mining",
        Labors::HAULING => "Hauling",
        Labors::BUILDING => "Building",
        Labors::CRAFTING => "Crafting",
        Labors::WOODCUTTING => "Woodcutting",
        Labors::HUNTING => "Hunting",
        Labors::FARMING => "Farming",
        Labors::WRITING => "Writing",
        Labors::SMITHING => "Smithing",
        Labors::MEDICINE => "Medicine",
        _ => "Taming",
    }
}

/// The name of the labor in `slot` of `LABORS`.
pub(crate) fn labor_title(slot: u8) -> &'static str {
    let labor = crate::skills::LABORS.get(usize::from(slot));
    labor.map_or("Craft", |&l| labor_name(l))
}

/// The title of a book put into the tongue of `to`; a book already
/// translated keeps its first title.
pub fn translated_title(title: &str, to: Folk) -> String {
    let base = title.split(" (in ").next().unwrap_or(title);
    format!("{base} (in {})", to.name())
}

impl World {
    /// Adds an order to the scriptorium at `at`. A copy takes its
    /// medium from the book it copies.
    pub(super) fn queue_write(&mut self, at: Pos, kind: WriteKind, medium: Medium) {
        let medium = match kind {
            WriteKind::Copy(original) => match self.people.lore.books.get(original as usize) {
                Some(b) if !b.destroyed => b.medium,
                _ => return,
            },
            WriteKind::Translate(original, to) => {
                match self.people.lore.books.get(original as usize) {
                    Some(b) if !b.destroyed && b.language != to => b.medium,
                    _ => return,
                }
            }
            // Nobody can order what a person wishes to tell.
            WriteKind::Own(_) => return,
            _ => medium,
        };
        if self.librarian.order.is_some_and(|(p, _)| p == at) {
            self.withdraw_library_order();
        }
        if self.is_wish_bench(at) {
            self.withdraw_wish();
        }
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        if shop.kind != crate::WorkshopKind::Scriptorium || shop.writes.len() >= WRITE_QUEUE {
            return;
        }
        shop.writes.push(WriteOrder { kind, medium });
        self.rooms_version += 1;
    }

    /// Ends every write order of the scriptorium at `at`, and its scribe.
    pub(super) fn clear_writes(&mut self, at: Pos) {
        self.library_order_done(at);
        self.wish_cleared(at);
        let Some(shop) = self.workshops.get_mut(&at) else {
            return;
        };
        shop.writes.clear();
        shop.write_progress = 0;
        let worker = shop.worker;
        self.rooms_version += 1;
        if let Some(cid) = worker.filter(|&c| self.is_scribe(c)) {
            self.drop_craft(cid);
        }
    }

    /// Whether the citizen is working a write order.
    pub(super) fn is_scribe(&self, cid: CitizenId) -> bool {
        self.citizens
            .get(cid)
            .and_then(|c| c.craft)
            .is_some_and(|k| k.writing)
    }

    /// Whether `cid` may write at the bench at `at`: an adult with the
    /// writing labor and some crafting skill, whom its profile admits.
    pub(super) fn can_write(&self, cid: CitizenId, at: Pos) -> bool {
        let Some(c) = self.citizens.get(cid) else {
            return false;
        };
        self.allowed_labors(cid).contains(Labors::WRITING)
            && c.labors.contains(Labors::WRITING)
            && c.skills.level(Labors::CRAFTING) > 0
            && self.workshops.get(&at).is_some_and(|w| w.admits(cid))
    }

    /// Whether the order is to copy a book that is wet.
    fn copies_wet(&self, kind: WriteKind) -> bool {
        matches!(kind, WriteKind::Copy(b) | WriteKind::Translate(b, _) if self.book_wet(b))
    }

    /// Only those with the gift can write or copy arcane books.
    pub(super) fn can_write_arcane(&self, cid: CitizenId, kind: WriteKind) -> bool {
        let arcane = |book: BookId| {
            self.people
                .lore
                .books
                .get(book as usize)
                .is_some_and(|b| b.contents.iter().any(|k| matches!(k, Knowledge::Arcane(_))))
        };
        let needs = match kind {
            WriteKind::Spells => true,
            WriteKind::Copy(b) | WriteKind::Translate(b, _) => arcane(b),
            _ => false,
        };
        !needs || self.has_aptitude(cid)
    }

    pub(super) fn colony_known(&self) -> Known {
        let map = &self.world_map;
        Known::of(
            &Names {
                people: &self.people,
                settlements: &map.settlements,
                factions: &map.factions,
                first_king: map.first_elven_king,
                length: map.history_years,
                history_seed: map.history_seed,
            },
            true,
        )
    }

    /// The title and words of a book of `kind` that `cid` can write from
    /// what the colony knows, or none when there is nothing to write.
    pub(super) fn book_for(
        &self,
        known: &Known,
        cid: CitizenId,
        kind: WriteKind,
    ) -> Option<(String, Vec<Knowledge>)> {
        let c = self.citizens.get(cid)?;
        match kind {
            WriteKind::History => {
                let seen: Vec<usize> = self
                    .people
                    .history
                    .entries()
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| known.sees(e))
                    .map(|(i, _)| i)
                    .collect();
                let from = seen.len().saturating_sub(crate::HISTORY_BOOK_ENTRIES);
                let chosen = &seen[from..];
                let entries = self.people.history.entries();
                let place = chosen.iter().rev().find_map(|&i| {
                    entries[i]
                        .what
                        .subjects()
                        .into_iter()
                        .find_map(|s| match s {
                            Subject::Place(p) => Some(p),
                            _ => None,
                        })
                })?;
                let name = &self.world_map.settlements[usize::from(place)].name;
                let words = chosen
                    .iter()
                    .map(|&i| Knowledge::History(i as u32))
                    .collect();
                Some((format!("A History of {name}"), words))
            }
            WriteKind::Lore => {
                let (labor, _) = c.skills.best(1).into_iter().next()?;
                let slot = crate::skills::labor_index(labor) as u8;
                Some((
                    format!("On {}", labor_name(labor)),
                    vec![Knowledge::Lore(slot)],
                ))
            }
            WriteKind::Belief => {
                let god = c.faith.deity?;
                let name = &self.people.pantheon.get(usize::from(god))?.name;
                Some((format!("Hymns of {name}"), vec![Knowledge::Belief(god)]))
            }
            WriteKind::Map => {
                let sites = &self.world_map.settlements;
                let known_sites: Vec<u16> = (0..sites.len() as u16)
                    .filter(|&s| known.place(s))
                    .collect();
                let mapped = |s: u16| {
                    self.people
                        .lore
                        .books
                        .iter()
                        .any(|b| !b.destroyed && b.contents.contains(&Knowledge::Map(s)))
                };
                let fresh: Vec<u16> = known_sites
                    .iter()
                    .copied()
                    .filter(|&s| !mapped(s))
                    .collect();
                let pool = if fresh.is_empty() {
                    &known_sites
                } else {
                    &fresh
                };
                if pool.is_empty() {
                    return None;
                }
                let mut rng = Rng::mixed(self.tick ^ u64::from(cid.index()) ^ WRITE_SALT);
                let site = pool[(rng.next_u64() % pool.len() as u64) as usize];
                let name = &sites[usize::from(site)].name;
                Some((format!("Map of {name}"), vec![Knowledge::Map(site)]))
            }
            WriteKind::Spells => {
                let words: Vec<Knowledge> = c
                    .spells
                    .list()
                    .into_iter()
                    .map(|s| Knowledge::Arcane(u16::from(s.0)))
                    .collect();
                (!words.is_empty()).then(|| ("Arcane Writing".to_string(), words))
            }
            WriteKind::Copy(original) => {
                let from = self.people.lore.books.get(original as usize)?;
                (!from.destroyed && !self.book_wet(original))
                    .then(|| (from.title.clone(), from.contents.clone()))
            }
            WriteKind::Translate(original, to) => {
                let from = self.people.lore.books.get(original as usize)?;
                if from.destroyed
                    || self.book_wet(original)
                    || !self.reads(cid, from.language)
                    || !self.reads(cid, to)
                {
                    return None;
                }
                Some((translated_title(&from.title, to), from.contents.clone()))
            }
            WriteKind::Own(_) => self.wish_of(cid),
        }
    }

    /// Where the materials for `books` books of `medium` lie: the unreserved
    /// piles in the bench's region it may take from, or none if the
    /// colony is short of any.
    pub(super) fn plan_inputs(
        &self,
        at: Pos,
        medium: Medium,
        books: u16,
    ) -> Option<Vec<(Pos, u16)>> {
        let region = self.reach.region(&self.map, at)?;
        let limit = self.input_limit(at);
        let mut plan = Vec::new();
        for &(options, count) in write_needs(medium) {
            let mut left = count * books;
            for (&p, pile) in &self.piles {
                if left == 0 {
                    break;
                }
                let free = pile.amount.saturating_sub(pile.reserved);
                if free == 0
                    || !options.contains(&pile.material)
                    || limit.as_ref().is_some_and(|t| !t.contains(&p))
                    || self.reach.region(&self.map, p) != Some(region)
                {
                    continue;
                }
                let take = free.min(left);
                plan.push((p, take));
                left -= take;
            }
            if left > 0 {
                return None;
            }
        }
        Some(plan)
    }

    fn spend_inputs(&mut self, plan: &[(Pos, u16)]) {
        for &(p, n) in plan {
            if let Some(pile) = self.piles.get_mut(&p) {
                pile.amount -= n;
            }
            self.prune(p);
        }
        self.goods_version += 1;
    }

    /// Why the first write order of the scriptorium at `at` waits, if it
    /// does.
    pub fn write_blocker(&self, at: Pos) -> Option<&'static str> {
        let shop = self.workshops.get(&at)?;
        let order = shop.writes.first()?;
        if matches!(order.kind, WriteKind::Own(_)) {
            return None;
        }
        let scribes: Vec<CitizenId> = self
            .citizens
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| self.can_write(id, at))
            .collect();
        if scribes.is_empty() {
            return Some("No scribe");
        }
        if self.copies_wet(order.kind) {
            return Some("The book is wet");
        }
        let known = self.colony_known();
        if !scribes.iter().any(|&id| {
            self.can_write_arcane(id, order.kind) && self.book_for(&known, id, order.kind).is_some()
        }) {
            return Some("Nothing known to write");
        }
        if self.plan_inputs(at, order.medium, 1).is_none() {
            return Some("Short of materials");
        }
        None
    }

    /// Sends an idle scribe to each scriptorium whose first order can be
    /// started: its materials are at hand and someone can write it.
    pub(super) fn assign_writers(&mut self) {
        let open: Vec<Pos> = self
            .workshops
            .iter()
            .filter(|(_, w)| !w.writes.is_empty() && w.worker.is_none())
            .filter(|(_, w)| !matches!(w.writes[0].kind, WriteKind::Own(_)))
            .map(|(&p, _)| p)
            .collect();
        if open.is_empty() {
            return;
        }
        let mut waiting = self.waiting(Labors::WRITING);
        if waiting.is_empty() {
            return;
        }
        let known = self.colony_known();
        for p in open {
            let order = self.workshops[&p].writes[0];
            let Some(region) = self.reach.region(&self.map, p) else {
                continue;
            };
            if !waiting.any_in(region) || self.plan_inputs(p, order.medium, 1).is_none() {
                continue;
            }
            let fits: BTreeSet<CitizenId> = self
                .citizens
                .iter()
                .map(|(id, _)| id)
                .filter(|&id| {
                    self.can_write(id, p)
                        && self.can_write_arcane(id, order.kind)
                        && self.book_for(&known, id, order.kind).is_some()
                })
                .collect();
            let found = self.nearest_fit(p, p, &mut waiting, |cid, _| fits.contains(&cid));
            let Some((cid, path)) = found else {
                continue;
            };
            self.workshops.get_mut(&p).expect("open").worker = Some(cid);
            let citizen = self.citizens.get_mut(cid).expect("live");
            citizen.path = path;
            citizen.craft = Some(Craft {
                shop: p,
                fetch: None,
                barrel: None,
                writing: true,
            });
        }
    }

    /// One tick of a scribe's work: walk to the bench, then write until
    /// the book is done.
    pub(super) fn work_write(&mut self, cid: CitizenId, craft: Craft) {
        let at = self.citizens.get(cid).expect("live").pos;
        let Some(order) = self
            .workshops
            .get(&craft.shop)
            .and_then(|w| w.writes.first().copied())
        else {
            self.drop_craft(cid);
            return;
        };
        if at != craft.shop || self.copies_wet(order.kind) {
            self.drop_craft(cid);
            return;
        }
        let needed = self.work_ticks(cid, Labors::WRITING, WRITE_TICKS);
        self.practice(cid, Labors::WRITING);
        let shop = self.workshops.get_mut(&craft.shop).expect("live");
        shop.write_progress += 1;
        if shop.write_progress < needed {
            if self.sitting_over(craft.shop) {
                self.drop_craft(cid);
            }
            return;
        }
        let known = self.colony_known();
        let book = self.book_for(&known, cid, order.kind);
        let plan = self.plan_inputs(craft.shop, order.medium, 1);
        let (Some((title, words)), Some(plan)) = (book, plan) else {
            // The words or the materials went missing; the order waits.
            self.drop_craft(cid);
            return;
        };
        self.spend_inputs(&plan);
        let shop = self.workshops.get_mut(&craft.shop).expect("live");
        shop.writes.remove(0);
        shop.write_progress = 0;
        shop.worker = None;
        self.library_order_done(craft.shop);
        self.rooms_version += 1;
        self.citizens.get_mut(cid).expect("live").craft = None;
        let person = self.citizens.get(cid).and_then(|c| c.person);
        let skill = self
            .citizens
            .get(cid)
            .map_or(0, |c| c.skills.level(Labors::WRITING));
        let shelf = self.shelf_for(craft.shop);
        let made = match order.kind {
            WriteKind::Copy(original) => self.copy_book(shelf, original, person, skill),
            WriteKind::Translate(original, to) => {
                self.translate_book(shelf, original, to, title, person, skill)
            }
            _ => {
                let language = person.map_or(Folk::Men, |p| self.people.get(p).folk.speech());
                Some(self.write_book(shelf, title, person, order.medium, language, words))
            }
        };
        if let Some(item) = made {
            self.grade_book(item, skill, person);
        }
        if let WriteKind::Own(_) = order.kind {
            self.wish_written(cid, made, craft.shop);
        }
    }

    /// Where a new book is laid: a dry bookcase with room in reach of the
    /// bench, the nearest first, else the bench itself. Reach is the same
    /// walkable region and `SHELF_REACH` tiles; there is no room map yet.
    pub(super) fn shelf_for(&self, bench: Pos) -> Pos {
        let region = self.reach.region(&self.map, bench);
        self.furniture
            .iter()
            .filter(|(_, f)| f.book_capacity() > 0)
            .filter(|(p, f)| {
                p.z == bench.z
                    && self.water_depth(**p) == 0
                    && (p.x - bench.x).abs().max((p.y - bench.y).abs()) <= SHELF_REACH
                    && self.books_for(**p) < usize::from(f.book_capacity())
                    && self.reach.region(&self.map, **p) == region
            })
            .map(|(&p, _)| p)
            .min_by_key(|p| ((p.x - bench.x).abs() + (p.y - bench.y).abs(), p.y, p.x))
            .unwrap_or(bench)
    }

    pub(super) fn hash_writes(&self, h: &mut super::Fnv) {
        for (&p, w) in &self.workshops {
            h.pos(p);
            h.write(u64::from(w.write_progress));
            h.write(w.writes.len() as u64);
            for o in &w.writes {
                let (tag, id) = match o.kind {
                    WriteKind::History => (0, 0),
                    WriteKind::Lore => (1, 0),
                    WriteKind::Belief => (2, 0),
                    WriteKind::Map => (3, 0),
                    WriteKind::Spells => (6, 0),
                    WriteKind::Copy(b) => (4, u64::from(b)),
                    WriteKind::Translate(b, to) => (5, u64::from(b) << 4 | to as u64),
                    WriteKind::Own(person) => (7, u64::from(person)),
                };
                h.write(tag << 40 | id << 8 | o.medium as u64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_translated_title_names_the_tongue_and_keeps_the_first_title() {
        assert_eq!(translated_title("Mining", Folk::Elf), "Mining (in Elf)");
        assert_eq!(
            translated_title("Mining (in Elf)", Folk::Dwarf),
            "Mining (in Dwarf)"
        );
    }

    #[test]
    fn a_translation_to_the_books_own_tongue_or_of_a_lost_book_is_not_queued() {
        use crate::{Knowledge, Map, Medium, Rng};
        let mut w = World::new(Map::layered(1, 1, 1, 10, &mut Rng::new(1)));
        let at = crate::Pos::new(5, 5, 10);
        w.add_workshop(
            at,
            crate::world::Furniture::Workshop(crate::WorkshopKind::Scriptorium),
        );
        w.write_book(
            at,
            "Notes".into(),
            None,
            Medium::Scroll,
            Folk::Men,
            vec![Knowledge::Lore(0)],
        );
        let queued = |w: &World| w.workshops.get(&at).unwrap().writes.len();
        w.queue_write(at, WriteKind::Translate(0, Folk::Men), Medium::Scroll);
        assert_eq!(queued(&w), 0, "already in that tongue");
        w.queue_write(at, WriteKind::Translate(0, Folk::Elf), Medium::Scroll);
        assert_eq!(queued(&w), 1);
        w.lose_book(0, crate::LossReason::Fire);
        w.queue_write(at, WriteKind::Copy(0), Medium::Scroll);
        assert_eq!(queued(&w), 1, "a destroyed book is not copied");
    }
}
