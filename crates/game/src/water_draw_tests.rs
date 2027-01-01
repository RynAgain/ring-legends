use super::*;
use crate::render::{Art, Baked, Decor, part_chunk_water};
use crate::water::tests::ground;

const PX: usize = TILE as usize;

fn painted(map: &Map, marks: Decor, p: Pos) -> (Vec<[u8; 3]>, Option<Vec<[u8; 4]>>) {
    let art = Baked::new();
    let mut whole = vec![[0; 3]; PX * PX];
    art.paint(map, marks, p, &mut whole);
    let mut apart = vec![[7; 4]; PX * PX];
    let wet = art.part_water(map, marks, p, &mut apart);
    (whole, wet.then_some(apart))
}

#[test]
fn magma_and_dry_ground_leave_no_room_for_water() {
    let map = ground(|_, _| false);
    let p = Pos::new(9, 9, SURFACE);
    for magma in 0..=7 {
        let marks = Decor { magma, ..default() };
        assert_eq!(painted(&map, marks, p).1, None, "{magma} deep");
    }
    let mut chunk = vec![9; (CHUNK as usize * PX).pow(2) * 4];
    let none = vec![Decor::default(); 64 * 64];
    let level = (SURFACE, true);
    assert!(!part_chunk_water(
        &Baked::new(),
        &map,
        &none,
        level,
        (0, 0),
        &mut chunk
    ));
    assert!(chunk.iter().all(|&b| b == 9));
}

#[test]
fn what_lies_on_or_by_water_is_as_it_was_painted() {
    let map = ground(|x, _| x >= 8);
    let marks = Decor {
        stockpile: true,
        ..default()
    };
    let (whole, apart) = painted(&map, marks, Pos::new(8, 9, SURFACE));
    let apart = apart.expect("water");
    let bank: Vec<_> = (0..PX * PX).filter(|i| i % PX == 0).collect();
    for &i in &bank {
        let [r, g, b, a] = apart[i];
        assert!(255 - a < 40, "the bank is mostly land: {a}");
        let near = |one: u8, other: u8| i32::from(one).abs_diff(i32::from(other)) < 24;
        let [x, y, z] = whole[i];
        assert!(near(r, x) && near(g, y) && near(b, z), "{i}");
    }
    let (_, open) = painted(&map, Decor::default(), Pos::new(20, 9, SURFACE));
    assert!(open.expect("water").iter().all(|&c| c == [0, 0, 0, 1]));
}

#[test]
fn a_flood_that_stands_still_has_the_colour_of_its_depth() {
    let map = ground(|_, _| false);
    let still = [60.0, 110.0, 170.0];
    for water in 1..=7 {
        let marks = Decor { water, ..default() };
        let (whole, apart) = painted(&map, marks, Pos::new(9, 9, SURFACE));
        for (want, part) in whole.iter().zip(apart.expect("water")) {
            let share = f32::from(255 - part[3]) / 254.0;
            for i in 0..3 {
                let got = f32::from(part[i]) + share * still[i];
                assert!(
                    (got - f32::from(want[i])).abs() < 4.0,
                    "{water} deep: {got}"
                );
            }
        }
    }
}
