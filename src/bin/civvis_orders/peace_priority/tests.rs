use super::*;
use civvis::hex::distance;
use civvis::mirror::{StateCity, StateRival, StateUnit};

fn offer(player: i64) -> Order {
    Order {
        kind: "peace",
        subject: Some(player),
        verb: Some("MAKE_PEACE".to_owned()),
        pos: Some((0, 0)),
    }
}

fn board(groups: &[&[i32]]) -> StateSnapshot {
    StateSnapshot {
        cities: [5, 15]
            .into_iter()
            .map(|x| StateCity {
                x,
                y: 6,
                ..Default::default()
            })
            .collect(),
        rivals: groups
            .iter()
            .enumerate()
            .map(|(slot, xs)| StateRival {
                player: 4 + slot,
                at_war: true,
                units: xs
                    .iter()
                    .enumerate()
                    .map(|(i, &x)| StateUnit {
                        id: i as i64,
                        x,
                        y: 6,
                        combat: 25.0,
                        hp: 100.0,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn the_army_at_fukushima_gets_the_first_question() {
    let mut state = board(&[&[3, 4], &[6, 7, 16], &[13, 14, 16]]);
    state.rivals[2].units[1].embarked = Some(true);
    let mut batch = [offer(4), offer(5), offer(6)];
    batch[2].pos = None;
    assert_eq!(prioritize(&state, &mut batch, distance), Some(6));
    assert_eq!(
        batch.each_ref().map(|o| o.subject),
        [Some(6), Some(4), Some(5)]
    );
    assert_eq!(batch[0].pos, None);
    assert_eq!(batch[1].pos, Some((0, 0)));
    assert_eq!(prioritize(&state, &mut batch, distance), None);
}

#[test]
fn keep_ties_and_ignore_isolated_units_civilians_and_casualties() {
    let mut batch = [offer(4), offer(5)];
    let mut state = board(&[&[], &[3, 13, 14, 16, 18]]);
    state.rivals[1].units[2].combat = 0.0;
    state.rivals[1].units[3].hp = 0.0;
    assert_eq!(prioritize(&state, &mut batch, distance), None);
    let tied = board(&[&[3, 4], &[13, 14]]);
    assert_eq!(prioritize(&tied, &mut batch, distance), None);
    assert_eq!(batch[0].subject, Some(4));
}

#[test]
fn keep_each_rivals_limit_on_the_offer_that_moved() {
    // Fukushima (30/30), Hattin (13/0) and Tenochtitlan (0/10).
    for (gold, first, next) in [(120, 30, 30), (55, 13, 0), (41, 0, 10), (5000, 0, 300)] {
        let mut state = board(&[&[3], &[13, 14]]);
        state.gold = gold;
        let mut batch = [offer(4), offer(5)];
        batch[0].pos = Some((first, 0));
        batch[1].pos = Some((next, 0));
        assert_eq!(prioritize(&state, &mut batch, distance), Some(5));
        assert_eq!((batch[0].subject, batch[0].pos), (Some(5), Some((next, 0))));
        assert_eq!(
            (batch[1].subject, batch[1].pos),
            (Some(4), Some((first, 0)))
        );
    }
}

#[test]
fn do_not_cross_other_orders_or_reprice_a_deal() {
    let mut state = board(&[&[], &[3, 4]]);
    state.gold = 120;
    for (kind, pos, rival) in [
        ("buy", None, 4),
        ("peace", Some((20, 0)), 4),
        ("peace", Some((31, 0)), 4),
        ("peace", Some((-1, 0)), 4),
        ("peace", Some((30, 1)), 4),
        ("peace", Some((0, 1)), 4),
        ("peace", None, 33),
    ] {
        let mut batch = [
            offer(4),
            Order {
                kind,
                pos,
                ..offer(rival)
            },
            offer(5),
        ];
        assert_eq!(prioritize(&state, &mut batch, distance), None);
        assert_eq!(batch[0].subject, Some(4));
        assert_eq!(batch[2].subject, Some(5));
    }
    let mut batch = [offer(4), offer(5)];
    let mut neutral = state;
    neutral.rivals[1].at_war = false;
    assert_eq!(prioritize(&neutral, &mut batch, distance), None);
    assert_eq!(batch[0].subject, Some(4));
}

#[test]
fn the_host_distance_counts_a_shooter_across_the_map_seam() {
    let mut state = board(&[&[], &[23, 22]]);
    state.cities[0].x = 0;
    state.rivals[1].units[0].combat = 0.0;
    state.rivals[1].units[0].ranged = 25.0;
    let mut batch = [offer(4), offer(5)];
    assert_eq!(prioritize(&state, &mut batch, distance), None);
    let wrapped = |a: Pos, b: Pos| distance(a, b).min(distance(a, (b.0 - 24, b.1)));
    assert_eq!(prioritize(&state, &mut batch, wrapped), Some(5));
}
