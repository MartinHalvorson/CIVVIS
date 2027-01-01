use super::*;
use std::collections::BTreeMap;

/// Walked beside ids that only go up, a list answers as it does when searched: with gaps on
/// either side, ids asked twice, and ids past its end.
#[test]
fn a_list_walked_beside_ids_answers_as_when_searched() {
    let lists = [
        vec![],
        vec![4],
        vec![1, 2, 3, 9, 10, 40],
        vec![0, 5, 6, 7, 30, u32::MAX],
    ];
    let asked = [0, 1, 3, 3, 4, 5, 8, 9, 10, 10, 31, 40, 41, u32::MAX];
    for ids in lists {
        let list: BTreeMap<u32, u32> = ids.iter().map(|&id| (id, id ^ 7)).collect();
        let mut walked = list.iter().peekable();
        for id in asked {
            assert_eq!(beside(&mut walked, id), list.get(&id), "{id} in {ids:?}");
        }
    }
}
