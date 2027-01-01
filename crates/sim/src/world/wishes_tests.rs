use super::super::testkit::{citizen, hall};
use super::super::{Need, Stage, mood::ThoughtKind};
use super::*;
use crate::{ATLAS_SIZES, Atlas, Command, Furniture, Post, WorkshopKind, WorldMap, own_words};

const BENCH: Pos = Pos { x: 25, y: 13, z: 5 };

/// A hall with `n` grown people of the world's towns in it.
fn fort(n: usize) -> (World, Vec<CitizenId>) {
    let a = Atlas::generate(3, ATLAS_SIZES[0]);
    let site = (0..a.size)
        .flat_map(|y| (0..a.size).map(move |x| (x, y)))
        .find(|&(x, y)| a.can_settle(x, y))
        .expect("a site");
    let mut w = hall();
    w.set_migration(false);
    w.set_people(a.people.clone());
    w.set_world_map(WorldMap::new(&a, site));
    let towns = a.settlements.len() as SettlementId;
    let mut grown = (0..towns).map(|t| a.people.adults_at(Home::Town(t)).into_iter());
    let mut lines: Vec<_> = grown.by_ref().collect();
    let mut i = 0;
    while i < n {
        for line in &mut lines {
            let Some(person) = line.next().filter(|_| i < n) else {
                continue;
            };
            let at = Pos::new(i as i32 % 38, 1 + i as i32 / 38, 5);
            w.submit(Command::SpawnPerson { at, person });
            i += 1;
        }
    }
    w.apply_pending();
    let all = w.citizens.iter().map(|(id, _)| id).collect();
    (w, all)
}

/// A fort of ten with a scriptorium and what `n` books take.
fn scriptorium(n: u16) -> (World, Vec<CitizenId>) {
    use crate::material::{BINDING, INK, PAPER};
    let (mut w, all) = fort(10);
    let shop = Furniture::Workshop(WorkshopKind::Scriptorium);
    w.furniture.insert(BENCH, shop);
    w.add_workshop(BENCH, shop);
    for (y, goods, each) in [(10, PAPER, 2), (11, INK, 1), (12, BINDING, 1)] {
        w.add_goods(Pos::new(26, y, 5), goods, n * each);
    }
    for &cid in &all {
        w.citizens.get_mut(cid).unwrap().labors = Labors::NONE;
    }
    (w, all)
}

fn person(w: &World, cid: CitizenId) -> PersonId {
    w.citizens.get(cid).unwrap().person.unwrap()
}

fn demon(w: &mut World, name: &str) -> Monster {
    let id = w.put_beast_for_tests(Pos::new(30, 8, 5));
    w.wishes.moments.clear();
    let mut m = w.monsters.list.pop().unwrap();
    (m.id, m.name, m.breed) = (id, format!("{name}, a demon"), MonsterBreed::Demon);
    w.saw_monster(&m);
    m
}

/// Only what `cid` could tell of the fort's moments.
fn account_of(w: &World, cid: CitizenId) -> Option<Draft> {
    let drafts = w.drafts(cid, person(w, cid));
    drafts
        .into_iter()
        .find(|d| d.form == OwnForm::Account && !matches!(d.facts[0], Fact::Founded { .. }))
}

fn text(w: &World, book: &crate::Book) -> String {
    let lines = own_words(&w.record_names(), book);
    let lines = lines.iter().map(|(_, l)| crate::plain(l));
    lines.collect::<Vec<_>>().join("\n")
}

/// Lays down the book `cid` wishes to write, as the bench would.
fn finish(w: &mut World, cid: CitizenId) -> ItemId {
    let (title, words) = w.wish_of(cid).expect("a wish");
    let medium = w.wishes.wish.as_ref().unwrap().medium;
    let (who, folk) = (person(w, cid), w.people.get(person(w, cid)).folk);
    w.end_wish();
    w.write_book(Pos::new(10, 8, 5), title, Some(who), medium, folk, words)
}

fn book(w: &World, item: ItemId) -> crate::Book {
    let id = w.items.get(item).unwrap().book.unwrap();
    w.people.lore.books[id as usize].clone()
}

fn ease(w: &mut World) {
    let all: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
    for cid in all {
        let c = w.citizens.get_mut(cid).unwrap();
        for need in Need::ALL {
            c.needs.set(need, 0);
        }
    }
}

#[test]
fn who_fought_a_demon_can_write_of_it_and_names_it_and_who_came_later_cannot() {
    let (mut w, all) = fort(4);
    w.tick += 10;
    let m = demon(&mut w, "Gorzul");
    w.saw_strike(all[0], m.id);
    w.saw_strike(all[1], m.id);
    assert!(account_of(&w, all[0]).is_none(), "not while it lives");
    w.kill(all[3], crate::Death::Slain);
    w.saw_monster_fall(&m);
    w.citizens.get_mut(all[2]).unwrap().joined = w.tick + 1;
    assert!(account_of(&w, all[2]).is_none());
    let draft = account_of(&w, all[0]).expect("a thing to tell");
    let beast = Fact::Beast {
        foe: Foe::Demon(Word::new("Gorzul")),
        year: w.people.year,
        struck: true,
    };
    assert_eq!(draft.facts[0], beast);
    assert!(draft.titles.iter().all(|t| t.contains("Gorzul")));
    let words: Vec<_> = [Fact::Opens {
        form: OwnForm::Account,
        voice: Voice::Plain,
        roll: 0,
        year: w.people.year,
        age: 40,
        fort: Word::new("Hall"),
        to: None,
    }]
    .into_iter()
    .chain(draft.facts)
    .map(Knowledge::Own)
    .collect();
    let (who, mate) = (person(&w, all[0]), person(&w, all[1]));
    let at = Pos::new(10, 8, 5);
    let item = w.write_book(
        at,
        "G".into(),
        Some(who),
        Medium::Codex,
        crate::Folk::Men,
        words,
    );
    let said = text(&w, &book(&w, item));
    assert!(said.contains("Gorzul"), "{said}");
    assert!(said.contains(&w.people.get(mate).name()), "{said}");
}

#[test]
fn nobody_writes_of_whom_they_never_heard_the_end_of() {
    let (w, all) = fort(60);
    let mut seen = 0;
    for &cid in &all {
        let me = person(&w, cid);
        for d in w.drafts(cid, me) {
            for fact in &d.facts {
                if let Fact::Lost { who, .. } = *fact {
                    let (p, year) = (w.people.get(who), w.people.get(who).gone.unwrap().0);
                    assert_eq!(w.home_in(me, year), Some(p.home), "they lived there then");
                    assert!(year >= w.people.get(me).born);
                    assert!(w.tie(me, who).is_some());
                    seen += 1;
                }
            }
        }
    }
    assert!(seen > 10, "{seen} dead told of");
}

#[test]
fn with_nothing_to_tell_there_is_no_wish() {
    let (mut w, _) = fort(1);
    let nobody = citizen(&mut w, 20, 8);
    assert!(!w.start_wish(nobody));
    assert_eq!(w.wishes, Wishes::default());
}

/// Wishes in ten years of a fort of `n`, each written the day it came.
fn in_ten_years(n: usize) -> u64 {
    let (mut w, _) = fort(n);
    for _ in 0..10 * DAYS_PER_YEAR {
        w.tick += DAY_TICKS;
        w.people.year = 200 + (w.tick / YEAR_TICKS) as i32;
        w.wishes_day();
        w.wishes.wish = None;
    }
    let last = w.wishes.last.len() as u64;
    assert!(last > 1, "not always the same one");
    u64::from(w.wishes.count)
}

#[test]
fn a_fort_of_20_gets_about_a_book_a_year_and_one_of_80_a_few() {
    let few = in_ten_years(20);
    assert!((5..=18).contains(&few), "{few} in ten years at 20");
    let more = in_ten_years(80);
    assert!((22..=55).contains(&more), "{more} in ten years at 80");
}

#[test]
fn one_wish_at_a_time_and_a_year_between_two_of_one_person() {
    let (mut w, all) = fort(3);
    assert!(w.start_wish(all[0]));
    assert!(w.wish_weight(all[1]) > 0);
    assert_eq!(w.wish_weight(all[0]), 0);
    let count = w.wishes.count;
    for _ in 0..DAYS_PER_YEAR {
        w.tick += DAY_TICKS;
        w.wishes_day();
    }
    assert_eq!(w.wishes.count, count, "one is open");
    assert!(w.wish_weight(all[0]) > 0, "a year later");
}

#[test]
fn they_write_it_in_free_time_and_the_news_tells() {
    let (mut w, all) = scriptorium(4);
    let cid = all[2];
    assert!(w.start_wish(cid));
    let (_, title) = w.open_wish().map(|(c, t)| (c, t.to_string())).unwrap();
    let mut told = None;
    for _ in 0..6000 {
        ease(&mut w);
        w.step();
        for e in w.events() {
            if let Event::OwnBookWritten { citizen, book, .. } = *e {
                told = Some((citizen, book));
            }
        }
        if told.is_some() {
            break;
        }
    }
    let (by, book) = told.expect("written");
    assert_eq!(by, cid);
    let b = &w.people.lore.books[book as usize];
    assert_eq!(
        (b.title.as_str(), b.author),
        (title.as_str(), Some(person(&w, cid)))
    );
    assert!(own_form(b).is_some());
    assert_eq!(w.open_wish(), None);
    assert!(w.workshops[&BENCH].writes.is_empty());
    assert_eq!(w.check_invariants(), Ok(()));
}

/// A fort where the writer sits at the bench with their own book.
fn sitting() -> (World, CitizenId) {
    let (mut w, all) = scriptorium(4);
    let cid = all[2];
    ease(&mut w);
    assert!(w.start_wish(cid));
    w.tick = LOOK_PERIOD;
    w.run_wishes();
    assert!(w.is_wish_bench(BENCH));
    assert_eq!(w.workshops[&BENCH].worker, Some(cid));
    (w, cid)
}

#[test]
fn the_players_orders_go_before_a_wish() {
    let (mut w, cid) = sitting();
    w.queue_write(BENCH, WriteKind::Lore, Medium::Codex);
    let kinds = |w: &World| -> Vec<_> {
        let orders = w.workshops[&BENCH].writes.iter();
        orders.map(|o| o.kind).collect()
    };
    assert_eq!(kinds(&w), [WriteKind::Lore], "even one begun gives way");
    assert_eq!(w.workshops[&BENCH].worker, None);
    w.run_wishes();
    assert_eq!(kinds(&w), [WriteKind::Lore]);
    w.clear_writes(BENCH);
    w.queue_write(BENCH, WriteKind::Own(0), Medium::Codex);
    assert_eq!(kinds(&w), [], "nobody can order one");
    w.run_wishes();
    assert_eq!(w.workshops[&BENCH].worker, Some(cid), "they still wish it");
    w.queue_add(BENCH, 0, 3);
    w.run_wishes();
    assert_eq!(kinds(&w), [], "and so for paper");
    assert_eq!(w.check_invariants(), Ok(()));
}

#[test]
fn the_librarians_copies_go_before_a_wish() {
    let (mut w, all) = scriptorium(6);
    w.appoint(Post::Librarian, all[0]);
    let scribe = w.citizens.get_mut(all[1]).unwrap();
    scribe.labors = Labors::WRITING;
    let craft = crate::skills::labor_index(Labors::CRAFTING);
    scribe.skills.set_level(craft, 20);
    let words = (0..9).map(Knowledge::History).collect();
    let at = Pos::new(10, 2, 5);
    let tongue = w.people.get(person(&w, all[1])).folk;
    w.write_book(at, "Old".into(), None, Medium::Codex, tongue, words);
    ease(&mut w);
    assert!(w.start_wish(all[2]));
    w.run_library_orders();
    assert!(w.librarian.order.is_some());
    w.tick = LOOK_PERIOD;
    w.run_wishes();
    assert!(!w.is_wish_bench(BENCH));
}

#[test]
fn needs_alerts_and_the_switch_end_a_sitting() {
    for need in [Need::Hunger, Need::Thirst, Need::Sleep] {
        let (mut w, cid) = sitting();
        let c = w.citizens.get_mut(cid).unwrap();
        c.needs.set(need, u16::MAX);
        assert_ne!(c.needs.stage(need), Stage::Fine);
        w.run_wishes();
        assert!(w.citizens.get(cid).unwrap().craft.is_none());
        assert!(w.open_wish().is_some(), "they come back to it");
    }
    let (mut w, cid) = sitting();
    w.submit(Command::AddBurrow);
    w.apply_pending();
    w.raise_alert(0, false);
    assert!(w.sheltered(cid));
    w.run_wishes();
    assert!(w.citizens.get(cid).unwrap().craft.is_none(), "the alert");
    w.run_wishes();
    assert_eq!(w.workshops[&BENCH].worker, None, "not while it lasts");
    let (mut w, cid) = sitting();
    w.submit(Command::SetOwnBooks { on: false });
    w.apply_pending();
    assert!(w.citizens.get(cid).unwrap().craft.is_none());
    assert!(w.workshops[&BENCH].writes.is_empty());
    assert_eq!(w.open_wish(), None);
    for _ in 0..3 * DAYS_PER_YEAR {
        w.tick += DAY_TICKS;
        w.wishes_day();
    }
    assert_eq!(w.open_wish(), None, "off");
}

#[test]
fn a_wish_with_no_bench_or_too_little_paper_goes_after_some_days() {
    for stock in [0, 1] {
        let (mut w, all) = scriptorium(stock);
        ease(&mut w);
        assert!(w.start_wish(all[2]));
        w.tick = LOOK_PERIOD;
        w.run_wishes();
        assert!(!w.is_wish_bench(BENCH), "what there is makes {stock}");
        w.tick = WISH_LASTS - LOOK_PERIOD;
        w.run_wishes();
        assert!(w.open_wish().is_some());
        w.tick = WISH_LASTS;
        w.run_wishes();
        assert_eq!(w.open_wish(), None);
    }
}

#[test]
fn a_book_reads_the_same_after_a_save_and_after_the_writer_and_the_named_die() {
    let (mut w, all) = scriptorium(4);
    for &cid in &all[..6] {
        assert!(w.start_wish(cid));
        finish(&mut w, cid);
    }
    assert!(w.start_wish(all[6]));
    w.saw_raid(0, 9, false);
    let own = |w: &World| -> Vec<String> {
        let books = w.people.lore.books.iter().filter(|b| own_form(b).is_some());
        books.map(|b| text(w, b)).collect()
    };
    let before = own(&w);
    assert_eq!(before.len(), 6);
    assert!(
        before.iter().all(|t| t.is_ascii() && t.len() > 80),
        "{before:?}"
    );
    let mut back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.state_hash(), w.state_hash());
    assert_eq!(own(&back), before);
    assert_eq!(back.wish_of(all[6]), w.wish_of(all[6]));
    for &cid in &all {
        back.kill(cid, crate::Death::Slain);
    }
    back.people.year += 30;
    assert_eq!(own(&back), before);
}

#[test]
fn a_copy_with_slips_a_translation_and_a_lost_book_still_work() {
    let (mut w, all) = scriptorium(4);
    for &cid in &all {
        assert!(w.start_wish(cid));
        finish(&mut w, cid);
    }
    let first = 0..w.people.lore.books.len() as u32;
    let own: Vec<u32> = first
        .filter(|&b| own_form(&w.people.lore.books[b as usize]).is_some())
        .collect();
    let at = Pos::new(12, 8, 5);
    let mut slips = 0;
    for &id in &own {
        for turn in 0..20 {
            w.tick += turn;
            let item = w.copy_book(at, id, None, 0).expect("a copy");
            let copy = book(&w, item);
            let said = text(&w, &copy);
            assert_eq!(own_form(&copy), own_form(&w.people.lore.books[id as usize]));
            for d in &copy.drift {
                slips += 1;
                if let crate::Subject::Person(p) = d.shown {
                    let p = w.people.get(p);
                    assert!(said.contains(&p.given), "{} not in {said}", p.given);
                }
            }
            if copy.drift.is_empty() {
                assert_eq!(said, text(&w, &w.people.lore.books[id as usize]));
            }
            assert!(w.book_worth(item) > 0);
        }
    }
    assert!(slips > 0);
    let id = own[0];
    let before = text(&w, &w.people.lore.books[id as usize]);
    let item = w.translate_book(at, id, crate::Folk::Elf, "T".into(), None, 30);
    let other = book(&w, item.expect("put into another tongue"));
    assert_eq!(other.language, crate::Folk::Elf);
    assert_eq!(text(&w, &other), before, "the facts are the same");
    w.lose_book(id, crate::LossReason::Fire);
    assert!(w.people.lore.books[id as usize].destroyed);
    assert_eq!(text(&w, &w.people.lore.books[id as usize]), before);
}

#[test]
fn saves_from_before_load_with_nobody_wishing() {
    let (mut w, _) = fort(2);
    w.belongings.clear();
    for version in [89, 96, 99, 100] {
        let old = World::load_bytes(&w.save_bytes_as(version)).expect("an old save loads");
        assert_eq!(old.wishes, Wishes::default(), "version {version}");
        assert!(old.own_books());
    }
}

#[test]
fn a_memoir_or_letter_moves_who_knew_the_writer_more() {
    let (mut w, all) = fort(4);
    w.tick = 3 * YEAR_TICKS;
    w.people.year += 3;
    assert!(w.start_wish(all[0]));
    let item = finish(&mut w, all[0]);
    let id = w.items.get(item).unwrap().book.unwrap();
    let Knowledge::Own(Fact::Opens { form, .. }) =
        &mut w.people.lore.books[id as usize].contents[0]
    else {
        panic!("it opens");
    };
    *form = OwnForm::Memoir;
    let writer = person(&w, all[0]);
    assert_eq!(w.moved_by(all[0], id), 0, "not by their own");
    assert_eq!(w.moved_by(all[1], id), 2);
    w.kill(all[0], crate::Death::Slain);
    assert_eq!(w.moved_by(all[1], id), 2, "they knew them");
    w.citizens.get_mut(all[2]).unwrap().joined = w.tick;
    w.people.year += 2;
    assert_eq!(w.moved_by(all[2], id), 1, "a stranger");
    w.wishes
        .lost
        .insert(person(&w, all[3]), vec![(writer, Tie::Partner)]);
    assert_eq!(w.moved_by(all[3], id), 3);
    let at = w.citizens.get(all[1]).unwrap().pos;
    for _ in 0..2 {
        let c = w.citizens.get_mut(all[1]).unwrap();
        c.reading = Some(crate::Reading {
            at,
            book: id,
            left: 1,
        });
        w.work_reading(all[1]);
    }
    let felt = &w.citizens.get(all[1]).unwrap().feelings.thoughts;
    let felt = felt
        .iter()
        .filter(|t| t.kind == ThoughtKind::Moved(2))
        .count();
    assert_eq!(felt, 1);
}

#[test]
fn a_master_writes_of_their_craft_and_it_teaches() {
    let (mut w, all) = fort(2);
    let slot = crate::skills::labor_index(Labors::CRAFTING);
    let me = person(&w, all[0]);
    for other in 0..crate::skills::LABORS.len() {
        let c = w.citizens.get_mut(all[0]).unwrap();
        c.skills.set_level(other, 7);
    }
    assert!(w.craft_draft(all[0], me).is_empty(), "not yet a master");
    w.citizens
        .get_mut(all[0])
        .unwrap()
        .skills
        .set_level(slot, 20);
    let count = (0..40).find(|&t| {
        w.tick = t;
        let book = w.own_book(all[0], 0).unwrap();
        book.1.contains(&Knowledge::Lore(slot as u8))
    });
    assert!(count.is_some());
}

/// Twenty books of a played fort: `OWN_BOOKS_SAVE` is the save,
/// `OWN_BOOKS_YEARS` how long it runs on first, `OWN_BOOKS_OUT` the file.
#[test]
#[ignore = "reads a save and prints"]
fn twenty_books_of_a_fort() {
    use std::fmt::Write;
    let var = |name| std::env::var(name).expect(name);
    let bytes = std::fs::read(var("OWN_BOOKS_SAVE")).expect("the save");
    let mut w = World::load_bytes(&bytes).expect("loads");
    let years: u64 = var("OWN_BOOKS_YEARS").parse().expect("a number");
    for t in 0..years * YEAR_TICKS {
        w.step();
        if t % (YEAR_TICKS / 2) == 0 {
            let folk = w.citizens.iter().count();
            let (year, count) = (w.people.year, w.wishes.count);
            println!(
                "year {year}: {folk} people, {count} wishes, {} moments, {} benches, spare {}",
                w.wishes.moments.len(),
                w.workshops
                    .values()
                    .filter(|s| s.kind == WorkshopKind::Scriptorium)
                    .count(),
                w.spare_benches().is_some()
            );
        }
    }
    let mut out = String::new();
    let mut shown = 0;
    let mut show = |w: &World, b: &crate::Book, how: &str| {
        let by = b.author.map_or(String::new(), |p| {
            let p = w.people.get(p);
            format!("{}, {}, {}", p.name(), p.folk.name(), p.age(w.people.year))
        });
        shown += 1;
        let form = own_form(b).unwrap();
        write!(out, "## {shown}. {}\n\n{by}. {form:?}. {how}\n\n", b.title).unwrap();
        for line in text(w, b).lines() {
            write!(out, "{line}\n\n").unwrap();
        }
        shown
    };
    let books = w.people.lore.books.iter();
    for b in books.filter(|b| own_form(b).is_some() && b.copy_of.is_none()) {
        show(&w, b, "Written in play.");
    }
    let all: Vec<_> = w.citizens.iter().map(|(id, _)| id).collect();
    for cid in all.iter().cycle().step_by(7).take(all.len()).copied() {
        w.end_wish();
        if w.may_wish(cid) && !w.wishes.last.contains_key(&person(&w, cid)) && w.start_wish(cid) {
            let item = finish(&mut w, cid);
            let b = book(&w, item);
            if show(&w, &b, "Asked for.") >= 20 {
                break;
            }
        }
    }
    std::fs::write(var("OWN_BOOKS_OUT"), out).expect("writes");
}
