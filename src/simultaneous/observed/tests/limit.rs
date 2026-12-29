//! Limit major submissions without interfering with identity or turn closure.
use super::*;

#[derive(Clone)]
struct Opening {
    calls: usize,
    guards: [u32; 2],
}

impl Ai for Opening {
    fn take_turn(&mut self, view: &mut Game, pid: usize) {
        self.calls += 1;
        if view.players[pid].is_city_state() {
            for unit in self.guards {
                view.apply(pid, &Action::DisbandUnit { unit }).unwrap();
            }
        } else if view.players[pid].is_major() {
            assert!(view.log.is_empty());
            let city = settle(view, pid);
            let item = crate::game::Item::Unit {
                unit: crate::name!("builder"),
            };
            view.apply(pid, &Action::Produce { city, item }).unwrap();
            let tech = view.available_techs(pid)[0];
            view.apply(pid, &Action::Research { tech }).unwrap();
        }
    }
}

#[test]
fn the_limit_keeps_early_creations_and_leaves_the_minor_alone() {
    let mut base = table(2, 1);
    let minor = base.players.iter().find(|p| p.is_city_state()).unwrap().id;
    let guards = [(18, 11), (19, 11)].map(|pos| base.spawn_unit("warrior", minor, pos));
    for limit in [1, 2] {
        let mut g = base.clone();
        let mut ais = vec![Opening { calls: 0, guards }; g.players.len()];
        let (c, rows) = receipts::compare(&mut g, &mut ais, NonZeroUsize::new(limit));
        assert_eq!(rows.len(), 2 * limit);
        for row in &rows {
            assert!(row.seat < 2 && row.index < limit);
            assert_eq!(row.outcome, crate::simultaneous::OrderOutcome::Committed);
            assert!(g
                .log
                .iter()
                .any(|(seat, action)| *seat == row.seat && Some(action) == row.bound.as_ref()));
        }
        assert_eq!(
            (c.planned, c.applied, c.dropped),
            (2 * limit as u64 + 2, 2 * limit as u64 + 2, 0)
        );
        assert!(guards.iter().all(|id| !g.units.contains_key(id)));
        for pid in [0, 1, minor] {
            assert_eq!(ais[pid].calls, 1);
        }
        for pid in 0..2 {
            let cities = g.player_city_ids(pid);
            assert_eq!(cities.len(), 1);
            let started = g.log.iter().any(|(seat, a)| {
                *seat == pid && matches!(a, Action::Produce { city, .. } if *city == cities[0])
            });
            assert_eq!(started, limit == 2);
            assert!(!g
                .log
                .iter()
                .any(|(seat, a)| *seat == pid && matches!(a, Action::Research { .. })));
        }
    }
}

pub(super) fn capture_setup(another_city: bool) -> (Game, crate::Pos, u32, u32) {
    let mut g = table(3, 0);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let target = (13, 10);
    g.place_city(0, (1, 10), None);
    let city = g.place_city(1, target, None);
    if another_city {
        g.place_city(1, (13, 20), None);
    }
    g.place_city(2, (25, 10), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.turn = 45;
    g.cities.get_mut(&city).unwrap().hp = 0;
    let unit = g.spawn_unit("warrior", 0, (12, 10));
    g.board_written();
    (g, target, city, unit)
}

#[test]
fn a_capture_at_the_limit_still_closes_the_turn() {
    let (mut g, target, city, unit) = capture_setup(true);
    let assess = |v: &mut Game, pid: usize| {
        if pid == 0 {
            v.apply(pid, &Action::Attack { unit, target }).unwrap();
            v.apply(pid, &Action::KeepCity { city }).unwrap();
        }
    };
    let mut complete = g.clone();
    let full = play(&mut complete, assess);
    assert_eq!((full.applied, full.forced), (2, 0));
    let mut ais = vec![Controller(assess); g.players.len()];
    let mut c = SimultaneousCensus::default();
    assert!(step_observed_cycle_with_limit(
        &mut g,
        &mut ais,
        &mut c,
        NonZeroUsize::MIN
    ));
    assert_eq!((c.planned, c.applied, c.forced), (1, 1, 1));
    assert_eq!(g.cities[&city].owner, 0);
    assert_eq!(g.cities[&city].captured_from, None);
    assert_eq!(g.turn, complete.turn);
}
