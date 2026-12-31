use super::*;
use crate::mirror::{Snapshot, TilesChunk};

fn plot((x, y): Pos, owner: i32) -> Plot {
    serde_json::from_value(serde_json::json!({
        "x": x, "y": y, "o": owner, "t": "TERRAIN_GRASS",
    }))
    .unwrap()
}

#[test]
fn west_to_east_includes_known_plots_outside_the_dense_rectangle() {
    let mut index = PlotIndex::default();
    for (i, place) in [
        (256, 127),
        (0, 128),
        (255, 127),
        (4, 0),
        (1, 0),
        (2, 127),
        (258, 128),
        (-1, 0),
        (0, -1),
        (0, 0),
        (1, 0),
    ]
    .into_iter()
    .enumerate()
    {
        index.insert(place, plot(place, i as i32), (2, 0));
    }
    let old = index.clone();
    index.insert((4, 0), plot((4, 0), 43), (2, 1));
    for records in [&old, &index] {
        for y in [-1, 0, 1, 127, 128, 129] {
            for width in [0, 1, 4, 5, 255, 256, 257, 259] {
                let sweep = (0..width).filter_map(|x| records.get(&(x, y)).map(|p| (x, p.o)));
                assert!(
                    records.row(y, width).map(|(x, p)| (x, p.o)).eq(sweep),
                    "row {y} of width {width}"
                );
            }
        }
    }
}

#[test]
fn lookup_and_order_match_the_map_for_sparse_and_outlying_coordinates() {
    let mut sorted = BTreeMap::new();
    let mut indexed = PlotIndex::default();
    let mut positions = vec![
        (0, 0),
        (0, 128),
        (1, 0),
        (255, 127),
        (256, 0),
        (0, -1),
        (-1, 2),
        (i32::MAX, i32::MIN),
        (i32::MIN, i32::MAX),
        (0, 0),
    ];
    for i in 0..512 {
        positions.push(((i * 131) % 159, (i * 19) % 87));
    }
    for (i, &pos) in positions.iter().chain(positions.iter().rev()).enumerate() {
        let owner = i as i32;
        sorted.insert(pos, owner);
        indexed.insert(pos, plot(pos, owner), (owner as u32, 1));
        assert_eq!(indexed.get(&pos).unwrap().o, owner);
        assert_eq!(indexed.known(&pos).unwrap().written(), (owner as u32, 1));
        // A scan between two arrivals must not keep the next one out.
        assert_eq!(indexed.keys().count(), sorted.len());
        assert_eq!(indexed.len(), sorted.len());
    }
    assert!(indexed.layout.slots.len() <= 256 * 128);
    assert!(indexed.keys().eq(sorted.keys()));
    assert!(indexed
        .values()
        .map(|p| (p.x, p.y, p.o))
        .eq(sorted.iter().map(|(&(x, y), &o)| (x, y, o))));
    for (pos, known) in indexed.iter() {
        assert_eq!((known.plot().x, known.plot().y), pos);
        assert_eq!(known.written().0, sorted[&pos] as u32);
    }
    for x in -1..=256 {
        for y in -1..=128 {
            let pos = (x, y);
            assert_eq!(indexed.contains_key(&pos), sorted.contains_key(&pos));
            assert_eq!(indexed.get(&pos).map(|p| p.o), sorted.get(&pos).copied());
        }
    }
}

#[test]
fn changes_to_a_snapshot_never_change_a_saved_prefix_or_another_board() {
    let chunk = |plots| TilesChunk {
        turn: 12,
        width: 100,
        height: 60,
        chunk: 0,
        plots,
    };
    let prefix = Snapshot::from_chunks(&[chunk(vec![plot((5, 2), 1), plot((0, 0), 4)])]);
    let mut board = prefix.clone();
    assert!(std::ptr::eq(
        prefix.plot((5, 2)).unwrap(),
        board.plot((5, 2)).unwrap()
    ));
    assert!(board.set_improvement((5, 2), "IMPROVEMENT_FARM"));
    assert!(!board.set_improvement((5, 3), "IMPROVEMENT_FARM"));
    assert!(prefix.plot((5, 2)).unwrap().im.is_none());
    board.merge_plots(&chunk(vec![plot((5, 2), 2), plot((5, 3), 3)]), 1);
    assert_eq!(board.plot_later_in_turn((5, 2), 12, 0).unwrap().o, 2);
    assert!(prefix.plot_later_in_turn((5, 2), 12, 0).is_none());
    assert_eq!(prefix.plot((5, 2)).unwrap().o, 1);
    assert!(!prefix.is_revealed((5, 3)));
    assert!(std::ptr::eq(
        prefix.plot((0, 0)).unwrap(),
        board.plot((0, 0)).unwrap()
    ));
    assert_eq!(
        board.revealed_positions().collect::<Vec<_>>(),
        [(0, 0), (5, 2), (5, 3)]
    );
}

#[test]
fn changing_one_place_shares_the_other_records_and_keeps_the_old_stamp() {
    let mut current = PlotIndex::default();
    for x in 0..5 {
        current.insert((x, 1), plot((x, 1), 0), (7, 1));
    }
    let prefix = current.clone();
    let old = prefix.known(&(1, 1)).unwrap();
    let ground = old.ground();
    current.get_mut(&(1, 1)).unwrap().t = Some("TERRAIN_PLAINS".into());
    *current.written_mut(&(1, 1)).unwrap() = (8, 2);
    current.insert((4, 1), plot((4, 1), 1), (8, 2));
    let changed = current.known(&(1, 1)).unwrap();
    assert_ne!(changed.ground(), ground);
    assert_eq!(old.ground(), ground);
    assert_eq!(old.written(), (7, 1));
    assert_eq!(changed.written(), (8, 2));
    let untouched = (2, 1);
    assert!(std::ptr::eq(
        current.known(&untouched).unwrap(),
        prefix.known(&untouched).unwrap()
    ));
    let edits = current.rewritten_since(&prefix).unwrap();
    assert_eq!(
        edits.iter().map(|e| e.place).collect::<Vec<_>>(),
        [(1, 1), (4, 1)]
    );
    assert!(std::ptr::eq(edits[0].before.unwrap(), old));
    assert!(std::ptr::eq(edits[0].now, changed));
}

#[test]
fn the_ground_of_a_plot_is_named_anew_when_the_plot_changes() {
    let ground = |index: &PlotIndex| index.known(&(3, 4)).unwrap().ground();
    let mut index = PlotIndex::default();
    index.insert((3, 4), plot((3, 4), 0), (1, 0));
    let grass = Some((crate::name!("grassland"), false));
    assert_eq!(ground(&index).terrain, grass);
    assert_eq!(
        (ground(&index).feature, ground(&index).resource),
        (None, None)
    );

    let before = index.clone();
    let changed = index.get_mut(&(3, 4)).unwrap();
    changed.t = Some("TERRAIN_PLAINS_HILLS".into());
    changed.f = Some("FEATURE_FOREST".into());
    changed.r = Some("RESOURCE_IRON".into());
    assert_eq!(
        ground(&index),
        Ground {
            terrain: Some((crate::name!("plains"), true)),
            feature: Some(crate::name!("forest")),
            resource: Some(crate::name!("iron")),
        }
    );
    assert_eq!(ground(&before).terrain, grass);

    index.insert((3, 4), plot((3, 4), 0), (2, 0));
    assert_eq!(ground(&index).terrain, grass);

    // A name the vocabulary leaves out, one it does not hold, and none at all.
    let odd = index.get_mut(&(3, 4)).unwrap();
    odd.t = Some("TERRAIN_OF_ANOTHER_MOD".into());
    odd.r = Some("RESOURCE_LEY_LINE".into());
    let nothing = Ground {
        terrain: None,
        feature: None,
        resource: None,
    };
    assert_eq!(ground(&index), nothing);
    index.get_mut(&(3, 4)).unwrap().t = None;
    assert_eq!(ground(&index), nothing);
}
