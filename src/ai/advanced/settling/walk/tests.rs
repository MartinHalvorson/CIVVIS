use super::*;

#[test]
fn a_cheaper_approach_can_avoid_a_river() {
    let map = WorldMap::arena(2, 2);
    let at = |pos| map.tiles.index_of(pos).unwrap();
    let start = at((0, 0));
    let goal = at((1, 0));
    let via = at((0, 1));
    let neighbors = map.neighbor_indices(start);
    let crossing = neighbors
        .as_slice()
        .iter()
        .position(|&i| i as usize == goal)
        .unwrap();
    let mut rivers = [0; 4];
    rivers[start] = 1 << crossing;
    let mut steps = [CLOSED; 4];
    steps[goal] = 1;
    steps[via] = 1;
    let direct = costs(&map, start, &steps, &rivers, |i| i != via).unwrap();
    assert_eq!(direct[goal], 3);
    assert_eq!(direct[via], u16::MAX);
    let detour = costs(&map, start, &steps, &rivers, |_| true).unwrap();
    assert_eq!(detour[goal], 2);
    steps[via] = 0;
    let free = costs(&map, start, &steps, &rivers, |_| true).unwrap();
    assert_eq!(free[goal], 1);
    assert_eq!(
        direct[goal], 3,
        "later searches cannot edit an earlier result"
    );
}

#[test]
fn an_expensive_second_approach_still_triggers_the_overflow_fallback() {
    // Cross 4,367 rivers at 15 points each. The direct last step fits
    // with one point to spare. A more expensive way from the side still
    // has to send this search to the general solver.
    let map = WorldMap::arena(4369, 2);
    let at = |pos| map.tiles.index_of(pos).unwrap();
    let mut rivers = vec![0b11_1111; map.tiles.len()];
    let mut steps = vec![CLOSED; map.tiles.len()];
    for x in 0..4369 {
        steps[at((x, 0))] = 13;
    }
    rivers[at((4367, 0))] = 0;
    let start = at((0, 0));
    let before = costs(&map, start, &steps, &rivers, |_| true).unwrap();
    assert_eq!(before[at((4368, 0))], LIMIT - 1);
    steps[at((4367, 1))] = 1;
    assert!(costs(&map, start, &steps, &rivers, |_| true).is_none());
    assert_eq!(
        costs(&map, start, &steps, &rivers, |_| false).unwrap()[start],
        0
    );
}

#[test]
fn mixed_prices_match_a_heap_search_across_wraps_and_bucket_turns() {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    for map in [WorldMap::arena(21, 12), WorldMap::new(17, 13)] {
        let n = map.tiles.len();
        for start in [0, n / 2, n - 1] {
            let steps: Vec<_> = (0..n)
                .map(|i| [0, 1, 13, 3, 5, CLOSED, 2][(i + start) % 7])
                .collect();
            let rivers: Vec<_> = (0..n).map(|i| (i * 43 + start) as u8).collect();
            let mut expected = vec![u16::MAX; n];
            expected[start] = 0;
            let mut queue = BinaryHeap::from([Reverse((0u16, start))]);
            while let Some(Reverse((distance, tile))) = queue.pop() {
                if distance != expected[tile] {
                    continue;
                }
                for (slot, &neighbor) in map.neighbor_indices(tile).as_slice().iter().enumerate() {
                    let index = neighbor as usize;
                    if steps[index] == CLOSED {
                        continue;
                    }
                    let mut price = distance + u16::from(steps[index]);
                    if rivers[tile] & (1 << slot) != 0 {
                        price += 2;
                    }
                    if price < expected[index] {
                        expected[index] = price;
                        queue.push(Reverse((price, index)));
                    }
                }
            }
            let actual = costs(&map, start, &steps, &rivers, |_| true).unwrap();
            assert_eq!(&*actual, expected);
        }
    }
}
