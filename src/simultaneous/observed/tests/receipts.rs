//! A literal match against the final log can lose a committed order or
//! attribute it to a different plan. Check the cursor itself in each case.
use super::*;
use crate::game::Item;
use crate::simultaneous::OrderOutcome::{Committed, Dropped, Skipped};

// The optional receipts must not affect the journal, game or census.
pub(super) fn compare<A: Ai + Clone>(
    g: &mut Game,
    ais: &mut [A],
    limit: Option<NonZeroUsize>,
) -> (SimultaneousCensus, Vec<OrderReceipt>) {
    let mut other = g.clone();
    let mut plain = ais.to_vec();
    let mut prior = SimultaneousCensus::default();
    assert!(match limit {
        Some(n) => step_observed_cycle_with_limit(&mut other, &mut plain, &mut prior, n),
        None => step_observed_cycle(&mut other, &mut plain, &mut prior),
    });
    let mut census = SimultaneousCensus::default();
    let mut rows = Vec::new();
    assert!(step_observed_cycle_with_receipts(
        g,
        ais,
        &mut census,
        limit,
        &mut rows
    ));
    assert!(g.log.iter().eq(other.log.iter()));
    assert_eq!(
        crate::protocol::save_value(g).unwrap(),
        crate::protocol::save_value(&other).unwrap()
    );
    assert_eq!(census.step_refusals, prior.step_refusals);
    assert_eq!(
        serde_json::to_value(&census).unwrap(),
        serde_json::to_value(&prior).unwrap()
    );
    (census, rows)
}

#[test]
fn the_trader_trained_during_upkeep_transfers_under_its_bound_id() {
    let mut g = table(2, 0);
    g.current = 1;
    let home = settle(&mut g, 1);
    let to = (17, 12);
    g.map.tiles.get_mut(&to).unwrap().terrain = crate::name!("grassland");
    let city = g.place_city(1, to, None);
    g.players[1].civics.insert(crate::name!("foreign_trade"));
    let item = Item::Unit {
        unit: crate::name!("trader"),
    };
    let due = g.item_cost_for_city(1, home, &item);
    g.apply(1, &Action::Produce { city: home, item }).unwrap();
    g.cities.get_mut(&home).unwrap().production = due - 0.1;
    g.current = 0;
    g.board_written();
    let turn = g.turn;
    let first = g.next_id;
    let seen = std::cell::Cell::new(None);
    let orders = |v: &mut Game, pid| {
        if pid == 0 {
            settle(v, pid);
        } else {
            let unit = v
                .player_unit_ids(pid)
                .into_iter()
                .find(|id| v.units[id].kind == "trader")
                .unwrap();
            seen.set(Some(unit));
            v.apply(pid, &Action::TransferTrader { unit, city })
                .unwrap();
        }
    };
    let mut ais = vec![Controller(orders); g.players.len()];
    let (c, mut rows) = compare(&mut g, &mut ais, None);
    assert_eq!((c.applied, c.dropped, rows.len()), (2, 0, 2));
    assert_eq!(g.cities[&first].owner, 0);
    let unit = seen.get().unwrap();
    let planned = Action::TransferTrader { unit, city };
    assert_ne!(unit, first);
    let actual = g
        .player_unit_ids(1)
        .into_iter()
        .find(|id| g.units[id].kind == "trader")
        .unwrap();
    assert_eq!(g.units[&actual].pos, to);
    assert_ne!(unit, actual);
    let bound = Action::TransferTrader { unit: actual, city };
    assert!(g.log.iter().any(|(seat, a)| *seat == 1 && *a == bound));
    assert!(!g.log.iter().any(|(_, a)| *a == planned));
    assert_eq!(
        rows[1],
        OrderReceipt {
            turn,
            seat: 1,
            index: 0,
            planned,
            bound: Some(bound),
            outcome: Committed,
        }
    );
    let first = rows.clone();
    let research = |v: &mut Game, pid| {
        let tech = v.available_techs(pid)[0];
        v.apply(pid, &Action::Research { tech }).unwrap();
    };
    let mut ais = vec![Controller(research); g.players.len()];
    assert!(step_observed_cycle_with_receipts(
        &mut g,
        &mut ais,
        &mut SimultaneousCensus::default(),
        None,
        &mut rows
    ));
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[..2], first);
    assert!(rows[2..].iter().all(|r| r.turn == turn + 1 && r.index == 0));
}

#[test]
fn a_raced_site_drops_the_town_and_its_production_but_keeps_research() {
    let mut g = table(2, 0);
    let sites = [(11, 12), (14, 12)];
    for site in sites {
        for pos in g.map.disk(site, 2) {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            *tile = crate::world::Tile::new(pos);
            tile.terrain = crate::name!("grassland");
        }
    }
    let settlers = [
        g.spawn_unit("settler", 0, sites[0]),
        g.spawn_unit("settler", 1, sites[1]),
    ];
    g.board_written();
    let plan = |v: &mut Game, pid: usize| {
        v.apply(
            pid,
            &Action::FoundCity {
                unit: settlers[pid],
            },
        )
        .unwrap();
        let city = v.city_at(sites[pid]).unwrap();
        let item = Item::Unit {
            unit: crate::name!("builder"),
        };
        v.apply(pid, &Action::Produce { city, item }).unwrap();
        let tech = v.available_techs(pid)[0];
        v.apply(pid, &Action::Research { tech }).unwrap();
    };
    let mut ais = vec![Controller(plan); g.players.len()];
    let (c, rows) = compare(&mut g, &mut ais, None);
    assert_eq!((c.planned, c.applied, c.dropped), (6, 4, 2));
    assert_eq!(rows.len(), 6);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!((row.seat, row.index), (i / 3, i % 3));
    }
    // Both players planned the same item, each against its own
    // provisional city. Only the winner gets an authoritative binding.
    let production = |row: &OrderReceipt| match &row.planned {
        Action::Produce { city, item } => (*city, item.clone()),
        _ => panic!("expected production"),
    };
    let (ours, item) = production(&rows[1]);
    let (theirs, other) = production(&rows[4]);
    assert_ne!(ours, theirs);
    assert_eq!(item, other);
    assert_eq!(
        rows[1].bound,
        Some(Action::Produce {
            city: g.city_at(sites[0]).unwrap(),
            item
        })
    );
    assert_eq!(rows[1].outcome, Committed);
    assert_eq!(rows[3].outcome, Dropped);
    assert_eq!(rows[3].bound.as_ref(), Some(&rows[3].planned));
    assert_eq!(rows[4].outcome, Dropped);
    assert_eq!(rows[4].bound, None);
    assert_eq!(rows[5].outcome, Committed);
}

#[test]
fn capture_skips_a_lost_seat_and_excludes_the_forced_resolution() {
    let (mut g, target, city, unit) = limit::capture_setup(false);
    let orders = |v: &mut Game, pid| {
        if pid == 0 {
            v.apply(pid, &Action::Attack { unit, target }).unwrap();
            v.apply(pid, &Action::KeepCity { city }).unwrap();
        } else {
            let tech = v.available_techs(pid)[0];
            v.apply(pid, &Action::Research { tech }).unwrap();
        }
    };
    let mut ais = vec![Controller(orders); g.players.len()];
    let (c, rows) = compare(&mut g, &mut ais, Some(NonZeroUsize::MIN));
    assert_eq!((c.planned, c.applied, c.dropped), (3, 2, 0));
    assert_eq!((c.lost_seats, c.forced), (1, 1));
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].outcome, Committed);
    assert_eq!(rows[1].planned, rows[2].planned);
    assert_eq!((rows[1].seat, rows[1].outcome), (1, Skipped));
    assert_eq!(rows[1].bound, None);
    assert_eq!((rows[2].seat, rows[2].outcome), (2, Committed));
}
