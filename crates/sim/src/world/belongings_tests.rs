use super::super::clothes::{ARRIVAL_SPARES, CLOTHES_DAYS, REPLACE_AT, TATTERED_AT};
use super::super::testkit::{Z, folk, hall};
use super::super::{Ask, Mood, Thought};
use super::*;
use crate::{Area, Climate, Command, DAY_TICKS, Death, Event, Need, WorkshopKind, ZoneKind};

fn at(x: i32, y: i32) -> Pos {
    Pos::new(x, y, Z)
}

/// A bedroom from (x, 10) to (x + 3, 12) of the first of `who`, shared by
/// the rest, with a bed at (x, 10) and `pieces` in the row below.
fn bedroom(w: &mut World, x: i32, who: &[CitizenId], pieces: &[Furniture]) -> ZoneId {
    w.set_zone(Area::new(at(x, 10), at(x + 3, 12)), Some(ZoneKind::Bedroom));
    let (id, _) = w.zone_at(at(x, 10)).unwrap();
    let z = w.zones.get_mut(id).unwrap();
    z.owner = who.first().copied();
    z.shared = who.iter().skip(1).copied().collect();
    w.place_furniture(Area::single(at(x, 10)), Furniture::Bed);
    for (i, &f) in pieces.iter().enumerate() {
        w.put_made_for_tests(at(x + i as i32, 11), f, m::WOOD);
    }
    id
}

fn give(w: &mut World, person: PersonId, things: &[MaterialId]) {
    w.belongings.insert(person, things.to_vec());
}

/// Every small thing in the world: owned, in piles and on raiders.
fn all_things(w: &World) -> u32 {
    let owned = w.belongings.values().map(|t| t.len() as u32);
    let piles = w.piles.values().filter(|p| is_small_thing(p.material));
    owned.sum::<u32>() + piles.map(|p| u32::from(p.amount)).sum::<u32>()
}

fn wakes(w: &mut World, cid: CitizenId, p: Pos) {
    w.citizens.get_mut(cid).unwrap().pos = p;
    w.events.clear();
    w.events.push(Event::NeedMet {
        citizen: cid,
        need: Need::Sleep,
    });
    w.update_mood();
    w.events.clear();
}

fn thinks(w: &World, cid: CitizenId, kind: ThoughtKind) -> bool {
    let c = w.citizens.get(cid).unwrap();
    c.feelings.thoughts.iter().any(|t| t.kind == kind)
}

/// Steps nights until `cid` takes something, or `most` have passed.
fn nights(w: &mut World, cid: CitizenId, bed: Pos, most: u64) {
    let had = w.things_of(cid).len();
    for _ in 0..most {
        w.tick += crate::DAY_TICKS;
        wakes(w, cid, bed);
        if w.things_of(cid).len() > had {
            return;
        }
    }
}

fn pile(w: &mut World, p: Pos, thing: MaterialId, n: u16) {
    w.set_stockpile(Area::single(p), true);
    w.drop_goods(p, thing, n);
    assert_eq!(w.piles[&p].amount, n);
}

#[test]
fn newcomers_bring_one_keepsake_and_keep_it_on_them() {
    let mut w = hall();
    let who = folk(&mut w, 30);
    for &(id, p) in &who {
        w.bring_keepsake(id);
        let own = w.things_of(id).to_vec();
        assert_eq!(own.len(), 1);
        assert!(is_small_thing(own[0]));
        w.bring_keepsake(id);
        assert_eq!(w.things_of(id), own, "only ever one");
        assert_eq!(w.belongings[&p], own);
    }
    assert!(w.own_piece(who[0].0, Furniture::Chest).is_none());
    assert!(w.piles.is_empty(), "none of it is in the stores");
    let nobody = w.add_citizen(at(5, 5), None);
    w.bring_keepsake(nobody);
    assert!(w.things_of(nobody).is_empty());
}

#[test]
fn settlers_and_arrivals_bring_a_keepsake_and_the_returned_do_not() {
    let mut w = hall();
    w.people = crate::Register::lineage(5, 6);
    let (a, b) = (w.people.living()[0], w.people.living()[1]);
    w.spawn_arrival(at(3, 3), a);
    w.spawn_person(at(4, 3), b);
    assert_eq!(w.belongings.keys().copied().collect::<Vec<_>>(), [a]);
}

#[test]
fn each_in_a_shared_room_has_their_own_chest_and_fewer_are_shared() {
    use Furniture::{Chest, Wardrobe};
    let mut w = hall();
    let who = folk(&mut w, 4);
    let [a, b, c, d] = [who[0].0, who[1].0, who[2].0, who[3].0];
    bedroom(&mut w, 10, &[a, b, c], &[Chest, Chest, Wardrobe]);
    assert_eq!(w.own_piece(a, Chest), Some(at(10, 11)));
    assert_eq!(w.own_piece(b, Chest), Some(at(11, 11)));
    assert_eq!(w.own_piece(c, Chest), Some(at(10, 11)));
    assert_eq!(w.own_piece(d, Chest), None);
    assert_eq!(w.piece_owners(at(10, 11)), [a, c]);
    assert_eq!(w.piece_owners(at(11, 11)), [b]);
    assert_eq!(w.piece_owners(at(12, 11)), [a, b, c]);
    assert!(w.piece_owners(at(10, 10)).is_empty(), "a bed is no chest");
    w.put_made_for_tests(at(30, 3), Chest, m::STONE);
    assert!(w.piece_owners(at(30, 3)).is_empty(), "in no room");
}

#[test]
fn with_a_wardrobe_they_change_on_waking_at_home() {
    let mut w = hall();
    let who = folk(&mut w, 2);
    let (a, b) = (who[0].0, who[1].0);
    for c in [a, b] {
        w.dress_for_site(c);
        w.citizens.get_mut(c).unwrap().clothes = REPLACE_AT + 1;
    }
    bedroom(&mut w, 10, &[a], &[Furniture::Wardrobe]);
    assert!(w.hangs_clothes(a) && !w.hangs_clothes(b));
    w.wear_clothes();
    assert_eq!(w.clothes_left(b), CLOTHES_DAYS, "from the pack, as ever");
    assert_eq!(w.clothes_left(a), REPLACE_AT, "not until they are home");
    wakes(&mut w, a, at(30, 3));
    assert_eq!(w.clothes_left(a), REPLACE_AT, "not where they slept rough");
    wakes(&mut w, a, at(10, 10));
    assert_eq!(w.clothes_left(a), CLOTHES_DAYS);
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES - 1);
    wakes(&mut w, a, at(10, 10));
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES - 1, "no need yet");
}

/// Who has a wardrobe changes for the season there, and waits for it a
/// little, but not in frost.
#[test]
fn the_other_set_hangs_in_the_wardrobe_until_they_are_home() {
    let mut w = hall();
    w.world_map.climate = Some(Climate {
        temperature: 8,
        rain: 0,
    });
    let who = folk(&mut w, 2);
    let (a, b) = (who[0].0, who[1].0);
    w.tick = 60 * DAY_TICKS;
    for c in [a, b] {
        w.dress_for_site(c);
    }
    bedroom(&mut w, 10, &[a], &[Furniture::Wardrobe]);
    w.tick += w.winter_wear_within(160).unwrap() * DAY_TICKS;
    w.wear_clothes();
    assert!(w.in_winter_clothes(b) && !w.in_winter_clothes(a));
    wakes(&mut w, a, at(30, 3));
    assert!(!w.in_winter_clothes(a), "not where they slept rough");
    wakes(&mut w, a, at(10, 10));
    assert!(w.in_winter_clothes(a));
    w.citizens.get_mut(a).unwrap().swap_sets();
    for _ in 0..2 {
        w.tick += DAY_TICKS;
        w.wear_clothes();
    }
    assert!(w.in_winter_clothes(a), "never home, so out of the pack");
}

#[test]
fn nobody_goes_ragged_for_being_kept_from_their_wardrobe() {
    let mut w = hall();
    let a = folk(&mut w, 1)[0].0;
    w.dress_for_site(a);
    w.citizens.get_mut(a).unwrap().clothes = REPLACE_AT;
    bedroom(&mut w, 10, &[a], &[Furniture::Wardrobe]);
    for _ in 0..REPLACE_AT {
        w.wear_clothes();
        assert!(w.clothes_left(a) > TATTERED_AT);
    }
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES - 1);
}

#[test]
fn spare_clothes_survive_the_wardrobe_and_the_room() {
    let mut w = hall();
    let who = folk(&mut w, 2);
    let (a, b) = (who[0].0, who[1].0);
    w.dress_for_site(a);
    let room = bedroom(&mut w, 10, &[a], &[Furniture::Wardrobe]);
    assert!(w.hangs_clothes(a));
    w.zones.get_mut(room).unwrap().owner = Some(b);
    assert!(!w.hangs_clothes(a));
    assert_eq!((w.pack_sets(a), w.pack_sets(b)), (ARRIVAL_SPARES, 0));
    w.zones.get_mut(room).unwrap().owner = Some(a);
    w.drop_furniture(at(10, 11));
    assert!(!w.hangs_clothes(a));
    assert_eq!(w.pack_sets(a), ARRIVAL_SPARES);
}

#[test]
fn someone_with_a_chest_takes_the_finest_spare_thing_now_and_then() {
    let mut w = hall();
    let who = folk(&mut w, 2);
    let (a, b) = (who[0].0, who[1].0);
    bedroom(&mut w, 10, &[a], &[Furniture::Chest]);
    bedroom(&mut w, 20, &[b], &[]);
    pile(&mut w, at(3, 3), m::BONE_CARVING, 9);
    pile(&mut w, at(4, 3), m::BEAST_CARVING, 9);
    pile(&mut w, at(5, 3), m::WOOD, 9);
    let goods = w.goods_version;
    nights(&mut w, a, at(10, 10), 400);
    assert_eq!(w.things_of(a), [m::BEAST_CARVING]);
    assert_eq!(w.piles[&at(4, 3)].amount, 8);
    assert!(w.goods_version > goods);
    assert!(thinks(&w, a, ThoughtKind::NewThing));
    nights(&mut w, a, at(10, 10), 400);
    assert_eq!(w.things_of(a), [m::BEAST_CARVING, m::BONE_CARVING]);
    nights(&mut w, a, at(10, 10), 400);
    assert_eq!(w.things_of(a).len(), 2, "one of each is enough");
    nights(&mut w, b, at(20, 10), 400);
    assert!(w.things_of(b).is_empty(), "no chest, nothing taken");
    assert_eq!(all_things(&w), 18);
}

#[test]
fn nobody_owns_more_than_three_things() {
    let mut w = hall();
    let (a, p) = folk(&mut w, 1)[0];
    bedroom(&mut w, 10, &[a], &[Furniture::Chest]);
    give(
        &mut w,
        p,
        &[m::BONE_CARVING, m::COPPER_COINS, m::GOLD_COINS],
    );
    pile(&mut w, at(3, 3), m::BEAST_CARVING, 9);
    nights(&mut w, a, at(10, 10), 400);
    assert_eq!(w.things_of(a).len(), MOST_THINGS);
}

/// What holds a thing back, and how a world gets there.
#[test]
fn nothing_the_fort_has_a_use_for_is_taken() {
    type Claim = fn(&mut World);
    let bench = |w: &mut World| {
        let kind = WorkshopKind::Carpenter;
        w.place_furniture(Area::single(at(30, 5)), Furniture::Workshop(kind));
        let makes = |r: &crate::Recipe| matches!(r.product, crate::Product::Bulk { material, .. } if material == m::BONE_CARVING);
        let shop = w.workshops.values_mut().next().expect("a bench");
        shop.recipe_for(makes).expect("carves")
    };
    let claims: [(&str, Claim); 8] = [
        ("few are left", |w| {
            w.piles.get_mut(&at(3, 3)).unwrap().amount = CARVINGS_LEFT as u16;
        }),
        ("spoken for", |w| {
            w.piles.get_mut(&at(3, 3)).unwrap().reserved = 9;
        }),
        ("not in the stores", |w| {
            w.set_stockpile(Area::single(at(3, 3)), false);
        }),
        ("in a vault", |w| {
            w.set_zone(Area::single(at(3, 3)), Some(ZoneKind::Vault));
        }),
        ("no export", |w| {
            w.demand = Some(crate::Demand {
                ask: Ask::NoExport {
                    material: m::BONE_CARVING,
                },
                realm: 0,
                deadline: u64::MAX,
                broken: false,
            });
        }),
        ("goods are asked for", |w| {
            w.demand = Some(crate::Demand {
                ask: Ask::Goods { worth: 50 },
                realm: 0,
                deadline: u64::MAX,
                broken: false,
            });
        }),
        ("a post asks for goods", |w| {
            w.post_demand_for_tests(crate::Post::Manager, Ask::Goods { worth: 50 });
        }),
        ("nothing", |_| {}),
    ];
    for (why, claim) in claims {
        let mut w = hall();
        let a = folk(&mut w, 1)[0].0;
        bedroom(&mut w, 10, &[a], &[Furniture::Chest]);
        pile(&mut w, at(3, 3), m::BONE_CARVING, 9);
        claim(&mut w);
        nights(&mut w, a, at(10, 10), 300);
        assert_eq!(w.things_of(a).is_empty(), why != "nothing", "{why}");
    }
    for keep in [true, false] {
        let mut w = hall();
        let a = folk(&mut w, 1)[0].0;
        bedroom(&mut w, 10, &[a], &[Furniture::Chest]);
        pile(&mut w, at(3, 3), m::BONE_CARVING, 9);
        let recipe = bench(&mut w);
        let p = *w.workshops.keys().next().unwrap();
        if keep {
            w.keep_set(p, recipe, 5);
        } else {
            w.submit(Command::QueueAdd {
                at: p,
                recipe,
                count: 2,
            });
            w.apply_pending();
        }
        assert!(w.thing_ordered(m::BONE_CARVING), "keep {keep}");
        nights(&mut w, a, at(10, 10), 300);
        assert!(w.things_of(a).is_empty(), "keep {keep}");
    }
}

/// A family with a thing each but the first, who has three: partner,
/// elder and younger child, sister and a stranger.
fn family() -> (World, [(CitizenId, PersonId); 6]) {
    let mut w = hall();
    w.people = crate::Register::lineage(7, 6);
    let living = (0..w.people.len() as PersonId).filter(|&p| w.people.get(p).alive());
    let who: Vec<PersonId> = living.take(6).collect();
    let who = [0, 1, 2, 3, 4, 5].map(|i| {
        (
            w.add_citizen(at(i, 0), Some(who[i as usize])),
            who[i as usize],
        )
    });
    let [a, b, c, d, e, stranger] = who.map(|(_, p)| p);
    let (ancestor, year) = (0, w.people.year);
    for (p, parent, age) in [
        (a, Some(ancestor), 60),
        (b, None, 58),
        (c, Some(a), 30),
        (d, Some(a), 28),
        (e, Some(ancestor), 55),
        (stranger, None, 40),
    ] {
        w.people.set_kin_for_tests(p, parent, year - age);
    }
    w.people.pair(a, b);
    give(
        &mut w,
        a,
        &[m::BONE_CARVING, m::BEAST_CARVING, m::GOLD_COINS],
    );
    (w, who)
}

#[test]
fn the_partner_inherits_first_then_children_then_kin_then_the_stores() {
    let (mut w, who) = family();
    let counts = |w: &World| who.map(|(_, p)| w.belongings.get(&p).map_or(0, Vec::len));
    let all = all_things(&w);
    w.kill(who[0].0, Death::OldAge);
    assert_eq!(counts(&w), [0, 3, 0, 0, 0, 0]);

    let (mut w, who) = family();
    give(&mut w, who[1].1, &[m::BONE_CARVING, m::COPPER_COINS]);
    give(&mut w, who[2].1, &[m::BONE_CARVING, m::COPPER_COINS]);
    w.kill(who[0].0, Death::OldAge);
    assert_eq!(
        counts(&w),
        [0, 3, 3, 1, 0, 0],
        "what one cannot take, the next does"
    );
    assert_eq!(all_things(&w), all + 4);

    let (mut w, who) = family();
    for i in [1, 2, 3] {
        w.kill(who[i].0, Death::OldAge);
    }
    w.kill(who[0].0, Death::OldAge);
    assert_eq!(counts(&w), [0, 0, 0, 0, 3, 0], "the sister");
    w.kill(who[4].0, Death::OldAge);
    assert_eq!(counts(&w), [0; 6], "a stranger gets nothing");
    assert!(w.belongings.is_empty());
    assert_eq!(all_things(&w), all, "it lies for the stores");
}

#[test]
fn who_dies_away_leaves_their_things_to_kin_at_home() {
    let (mut w, who) = family();
    w.take_off_map(who[0].0);
    w.settle_estates();
    assert_eq!(w.belongings[&who[0].1].len(), 3, "theirs while they live");
    w.people.die(who[0].1, crate::DeathCause::Expedition);
    w.settle_estates();
    assert!(!w.belongings.contains_key(&who[0].1));
    assert_eq!(all_things(&w), 3);
    assert_eq!(w.belongings[&who[2].1].len(), 3, "the eldest child");
}

#[test]
fn the_returned_still_own_their_things_and_the_exiled_take_them_along() {
    let (mut w, who) = family();
    w.take_off_map(who[0].0);
    let id = w.spawn_person(at(3, 3), who[0].1).expect("back");
    assert_eq!(w.things_of(id).len(), 3);
    w.exile(id);
    assert!(w.belongings.is_empty());
    assert!(w.piles.is_empty());
}

#[test]
fn a_chest_or_room_that_goes_loses_and_doubles_nothing() {
    for how in ["taken apart", "burnt", "smashed", "given away"] {
        let mut w = hall();
        let who = folk(&mut w, 2);
        let (a, p) = who[0];
        let room = bedroom(&mut w, 10, &[a], &[Furniture::Chest]);
        give(&mut w, p, &[m::BONE_CARVING, m::GOLD_COINS]);
        let chest = at(10, 11);
        assert_eq!(w.own_piece(a, Furniture::Chest), Some(chest));
        match how {
            "taken apart" => w.drop_furniture(chest),
            "burnt" => {
                w.fires.left.insert(chest, 1);
                w.consume(chest);
            }
            "smashed" => {
                w.citizens.get_mut(who[1].0).unwrap().pos = chest;
                w.tantrum(who[1].0, w.tick);
            }
            _ => w.zones.get_mut(room).unwrap().owner = Some(who[1].0),
        }
        assert_eq!(w.own_piece(a, Furniture::Chest), None, "{how}");
        assert_eq!(w.things_of(a), [m::BONE_CARVING, m::GOLD_COINS], "{how}");
        assert_eq!(all_things(&w), 2, "{how}");
        let grieved = matches!(how, "burnt" | "smashed");
        assert_eq!(thinks(&w, a, ThoughtKind::LostThing), grieved, "{how}");
        assert_eq!(w.check_invariants(), Ok(()), "{how}");
    }
}

#[test]
fn a_thief_robs_a_chest_of_its_finest_thing_once() {
    let mut w = hall();
    let who = folk(&mut w, 2);
    bedroom(&mut w, 10, &[who[0].0, who[1].0], &[Furniture::Chest]);
    let chest = at(10, 11);
    assert!(w.chests_to_rob().is_empty(), "an empty chest");
    give(&mut w, who[1].1, &[m::BONE_CARVING, m::BEAST_CARVING]);
    assert_eq!(w.chests_to_rob(), [chest]);
    assert_eq!(w.rob_chest(chest), Some(m::BEAST_CARVING));
    assert_eq!(w.things_of(who[1].0), [m::BONE_CARVING]);
    assert!(thinks(&w, who[1].0, ThoughtKind::LostThing));
    assert!(!thinks(&w, who[0].0, ThoughtKind::LostThing));
    assert_eq!(w.rob_chest(chest), Some(m::BONE_CARVING));
    assert_eq!(w.rob_chest(chest), None);
    assert!(w.belongings.is_empty());
}

#[test]
fn own_things_gladden_a_little_and_do_not_outweigh_hunger_and_pain() {
    let (own, new, lost) = (
        ThoughtKind::OwnThings.weight(),
        ThoughtKind::NewThing.weight(),
        ThoughtKind::LostThing.weight(),
    );
    assert_eq!((own, new, lost), (1, 2, -3));
    assert!(own + new <= ThoughtKind::SleptInOwnRoom.weight());
    let mut w = hall();
    let (a, p) = folk(&mut w, 1)[0];
    bedroom(&mut w, 10, &[a], &[Furniture::Chest]);
    give(
        &mut w,
        p,
        &[m::BONE_CARVING, m::GOLD_COINS, m::BEAST_CARVING],
    );
    for _ in 0..5 {
        wakes(&mut w, a, at(10, 10));
    }
    let c = w.citizens.get_mut(a).unwrap();
    let times = |k| c.feelings.thoughts.iter().filter(|t| t.kind == k).count();
    assert_eq!(
        times(ThoughtKind::OwnThings),
        1,
        "three things are no gladder"
    );
    c.feelings.thoughts = [
        ThoughtKind::OwnThings,
        ThoughtKind::Hungry,
        ThoughtKind::Hurt,
    ]
    .into_iter()
    .map(|kind| Thought { kind, until: 9999 })
    .collect();
    assert_eq!(c.mood(), Mood::Unhappy, "hungry and in pain all the same");
}

#[test]
fn things_survive_a_save_and_an_older_world_has_none() {
    let (mut w, who) = family();
    let bare = {
        let mut w = World::load_bytes(&w.save_bytes()).unwrap();
        w.belongings.clear();
        w
    };
    let old = World::load_bytes(&bare.save_bytes_as(96)).expect("an older save loads");
    assert_eq!(old.state_hash(), bare.state_hash());
    assert!(old.belongings.is_empty());
    bedroom(
        &mut w,
        10,
        &[who[0].0],
        &[Furniture::Chest, Furniture::Wardrobe],
    );
    let back = World::load_bytes(&w.save_bytes()).expect("loads");
    assert_eq!(back.things_of(who[0].0), w.things_of(who[0].0));
    assert_eq!(back.state_hash(), w.state_hash());
    let hash = w.state_hash();
    w.belongings.get_mut(&who[0].1).unwrap().pop();
    assert_ne!(w.state_hash(), hash);
}
