//! A proposal can be refused. Only the committing board knows which one.

use super::*;
use crate::ai::Ai;
use crate::game::ActionFamilies;
use crate::simultaneous::{step_observed_cycle_with_receipts, OrderOutcome, SimultaneousCensus};

/// Our potential partner owns two Wines. Yesterday they gave another seat
/// Cocoa for either Silk or Spices. Both trades leave the same goods listed
/// in the partner's column. Neither partner shows us the other transaction.
fn market_with_import(incoming: &str) -> Game {
    let mut game = practice();
    game.duel_trades = Some(DuelTrades::CplFfa);
    game.players[0].met.remove(&2);
    game.players[2].met.remove(&0);
    game.record_contact(1, 2);
    for (pid, kind) in [(1, "cocoa"), (2, "silk")] {
        let city = game.player_city_ids(pid)[0];
        let plots = game.cities[&city]
            .owned_tiles
            .iter()
            .copied()
            .filter(|pos| game.city_at(*pos).is_none())
            .take(2)
            .collect::<Vec<_>>();
        assert_eq!(plots.len(), 2);
        for pos in plots {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.resource = Some(crate::name::Name::new(kind));
            tile.improvement = Some(crate::name!("plantation"));
            tile.pillaged = false;
        }
    }
    game.current = 1;
    game.turn -= 1;
    game.board_written();
    game.apply(
        1,
        &Action::Trade {
            player: 2,
            offer: Box::new(one("cocoa")),
            request: Box::new(one(incoming)),
        },
    )
    .unwrap();
    game.turn += 1;
    game.current = 0;
    game.board_written();
    assert_eq!(game.active_trade_deals.len(), 1);
    assert_eq!(
        game.resource_access_count(1, "silk"),
        i32::from(incoming == "silk")
    );
    game
}

fn offers(g: &Game) -> Vec<Action> {
    g.legal_actions_within(0, ActionFamilies::DEALS)
        .into_iter()
        .filter(|a| matches!(a, Action::Trade { .. }))
        .collect()
}

fn try_swap(v: &mut Game) -> Action {
    let menu = v.quick_deals(0);
    assert_eq!(menu.len(), 1);
    let q = &menu[0];
    assert_eq!(
        (q.partner, &q.offer, &q.request),
        (1, &one("silk"), &one("wine"))
    );
    assert_eq!(q.my_value, q.partner_value);
    assert_eq!(
        v.trade_utilities(0, 1, &q.offer, &q.request),
        (q.my_value, q.my_value)
    );
    assert!(v.active_trade_deals.is_empty());
    assert!(v.player_city_ids(1).is_empty());
    assert!(v.quick_deals(1).is_empty());
    assert!(v.player_decision_view(1).quick_deals(1).is_empty());
    let act = trade(q);
    assert_eq!(offers(v).as_slice(), std::slice::from_ref(&act));
    v.apply(0, &act).unwrap();
    assert!(v.apply(0, &act).is_err());
    assert!(offers(v).is_empty());
    assert!(v.active_trade_deals.is_empty());
    assert!(v.pending_deals.is_empty());
    assert_eq!(v.resource_access_count(0, "silk"), 2);
    assert_eq!(v.resource_access_count(0, "wine"), 0);
    assert_eq!(v.bought_luxuries(0), 0);
    let mut again = v.player_decision_view(0);
    assert!(again.quick_deals(0).is_empty());
    assert!(again.apply(0, &act).is_err());
    act
}

#[cfg(any())]
fn unseen_import_changes_neither_a_quote_nor_the_attempt() {
    let left = market_with_import("silk");
    let right = market_with_import("spices");
    assert_eq!(left.exportable_luxuries(1), right.exportable_luxuries(1));
    let mut a = left.player_decision_view(0);
    let mut b = right.player_decision_view(0);
    for _ in 0..3 {
        assert_eq!(a.quick_deals(0), b.quick_deals(0));
        let (mut l, mut r) = (a.clone(), b.clone());
        assert_eq!(try_swap(&mut l), try_swap(&mut r));
        assert_eq!(
            serde_json::to_value(l).unwrap(),
            serde_json::to_value(r).unwrap()
        );
        a = a.player_decision_view(0);
        b = b.player_decision_view(0);
    }
}

#[derive(Clone)]
struct Ask;
impl Ai for Ask {
    fn take_turn(&mut self, v: &mut Game, pid: usize) {
        if pid == 0 {
            try_swap(v);
        }
    }
}

#[cfg(any())]
fn only_the_commit_knows_whether_the_exchange_paid_the_recipient() {
    let mut attempts = Vec::new();
    for (incoming, outcome) in [
        ("silk", OrderOutcome::Dropped),
        ("spices", OrderOutcome::Committed),
    ] {
        let mut game = market_with_import(incoming);
        let mut seats = vec![Ask; game.players.len()];
        let mut census = SimultaneousCensus::default();
        let mut receipts = Vec::new();
        assert!(step_observed_cycle_with_receipts(
            &mut game,
            &mut seats,
            &mut census,
            None,
            &mut receipts
        ));
        assert!(!census.aborted);
        assert_eq!(receipts.len(), 1);
        let receipt = receipts.remove(0);
        assert_eq!(receipt.seat, 0);
        assert_eq!(receipt.bound.as_ref(), Some(&receipt.planned));
        attempts.push(receipt.planned);
        assert_eq!(receipt.outcome, outcome);
        let settled = i32::from(outcome == OrderOutcome::Committed);
        assert_eq!(game.active_trade_deals.len(), 1 + settled as usize);
        assert_eq!(game.resource_access_count(0, "silk"), 2 - settled);
        assert_eq!(game.resource_access_count(0, "wine"), settled);
        assert_eq!(game.resource_access_count(1, "wine"), 2 - settled);
    }
    assert_eq!(attempts[0], attempts[1]);
}

#[cfg(any())]
fn an_import_does_not_turn_the_last_listed_copy_into_a_spare() {
    let mut game = market_with_import("spices");
    // The rival connected a first local copy of the imported luxury.
    let city = game.player_city_ids(1)[0];
    let pos = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|&at| game.city_at(at).is_none() && game.map.get(at).unwrap().resource.is_none())
        .unwrap();
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.resource = Some(crate::name!("spices"));
    tile.improvement = Some(crate::name!("plantation"));
    tile.pillaged = false;
    game.board_written();
    assert_eq!(game.resource_access_count(1, "spices"), 2);
    assert_eq!(game.exportable_luxuries(1).of(crate::name!("spices")), 1);
    let view = game.player_decision_view(0);
    assert_eq!(view.quick_deals(0).len(), 1);
    assert_eq!(view.quick_deals(0)[0].item, "wine");
}

#[cfg(any())]
fn the_same_spare_cannot_go_to_a_second_partner_or_a_second_view() {
    let mut game = practice();
    game.duel_trades = Some(DuelTrades::CplFfa);
    let mut plan = game.player_decision_view(0);
    let terms = offers(&plan);
    assert_eq!(terms.len(), 2);
    plan.apply(0, &terms[0]).unwrap();
    assert!(plan.apply(0, &terms[1]).is_err());
    assert!(plan.player_decision_view(0).apply(0, &terms[1]).is_err());
    assert_eq!(plan.resource_access_count(0, "silk"), 2);
    assert_eq!(plan.log.len(), 1);
    // Our next observation starts from actual stock if the order was lost.
    assert_eq!(offers(&game.player_decision_view(0)), terms);
}

#[cfg(any())]
fn a_lost_spare_closes_the_offer_before_it_can_be_submitted() {
    let mut game = practice();
    game.duel_trades = Some(DuelTrades::CplFfa);
    let mut view = game.player_decision_view(0);
    let action = offers(&view).remove(0);
    let home = view.player_city_ids(0)[0];
    view.cities.get_mut(&home).unwrap().keepsakes = Default::default();
    view.board_written();
    assert!(offers(&view).is_empty());
    assert!(view.apply(0, &action).is_err());
}

#[cfg(any())]
fn a_human_is_asked_only_when_the_request_reaches_the_board() {
    let mut game = market();
    game.human_seats.insert(1);
    let mut plan = game.player_decision_view(0);
    let action = try_swap(&mut plan);
    game.apply(0, &action).unwrap();
    let deal = game.pending_deals[0].id;
    assert!(game.active_trade_deals.is_empty());
    assert!(game.player_decision_view(0).quick_deals(0).is_empty());
    game.current = 1;
    game.board_written();
    let mut declined = game.clone();
    declined.apply(1, &Action::RejectDeal { deal }).unwrap();
    assert_eq!(declined.resource_access_count(0, "silk"), 2);
    assert!(declined.player_decision_view(0).quick_deals(0).is_empty());
    game.apply(1, &Action::AcceptDeal { deal }).unwrap();
    assert_eq!(game.resource_access_count(0, "silk"), 1);
    assert_eq!(game.resource_access_count(0, "wine"), 1);
}

#[cfg(any())]
fn a_mirrored_host_never_supplies_simulated_offers() {
    let mut game = market();
    let pos = game.cities[&game.player_city_ids(0)[0]].pos;
    std::sync::Arc::make_mut(&mut game.host_observed).insert(pos);
    let view = game.player_decision_view(0);
    for g in [&game, &view, &view.player_decision_view(0)] {
        assert!(g.quick_deals(0).is_empty());
        assert!(offers(g).is_empty());
    }
}

#[cfg(any())]
fn a_suzerain_sees_the_extra_copy_once_and_can_offer_only_its_own() {
    let mut g = Game::new_full(2, 40, 24, 774_261, 250, 1, false);
    g.turn = 12;
    g.duel_trades = Some(DuelTrades::CplFfa);
    let client = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let minor = g.player_city_ids(client)[0];
    let center = g.cities[&minor].pos;
    let far = g
        .map
        .tiles
        .keys()
        .copied()
        .max_by_key(|&p| g.wdist(p, center))
        .unwrap();
    let away = g
        .map
        .tiles
        .keys()
        .copied()
        .max_by_key(|&p| g.wdist(p, center).min(g.wdist(p, far)))
        .unwrap();
    let home = g.found_city_for(0, far, None);
    let rival = g.found_city_for(1, away, None);
    let silk = crate::name!("silk");
    let plant = crate::name!("plantation");
    for _ in 0..2 {
        g.cities
            .get_mut(&rival)
            .unwrap()
            .keepsakes
            .send_home(crate::name!("wine"));
    }
    g.record_contact(0, 1);
    g.record_contact(0, client);
    g.players[0].envoys.retain(|(minor, _)| *minor != client);
    g.players[0].envoys.push((client, 3));
    g.players[0].techs.insert(crate::name!("irrigation"));
    let plot = g.nbrs(center)[0];
    let tile = g.map.tiles.get_mut(&plot).unwrap();
    tile.owner_city = Some(minor);
    tile.resource = Some(silk);
    tile.improvement = Some(plant);
    let owned = &mut g.cities.get_mut(&minor).unwrap().owned_tiles;
    if !owned.contains(&plot) {
        owned.push(plot);
    }
    let next = g.cities[&home]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != far)
        .unwrap();
    g.map.tiles.get_mut(&next).unwrap().resource = Some(silk);
    let builder = g.spawn_unit("builder", 0, next);
    g.board_written();
    assert_eq!(g.suzerain_of(client), Some(0));
    let alone = g.player_decision_view(0);
    assert_eq!(alone.resource_access_count(0, "silk"), 1);
    assert!(alone.quick_deals(0).is_empty());

    g.cities.get_mut(&home).unwrap().keepsakes.send_home(silk);
    g.board_written();
    let mut v = g.player_decision_view(0);
    assert_eq!(g.resource_access_count(0, "silk"), 2);
    assert!(!v.cities[&minor].owned_tiles.contains(&plot));
    assert_eq!(v.exportable_luxuries(0).of(silk), 1);
    assert!(v
        .player_decision_view(1)
        .observed_luxury_adjustments
        .is_empty());
    let swap = trade(&v.quick_deals(0)[0]);
    for copies in [2, 3] {
        for _ in 0..2 {
            v = v.player_decision_view(0);
            assert_eq!(v.resource_access_count(0, "silk"), copies);
            assert_eq!(v.observed_luxury_adjustments.get(&(0, silk)), Some(&1));
            assert_eq!(offers(&v), [trade(&v.quick_deals(0)[0])]);
        }
        let mut attempt = v.clone();
        attempt.apply(0, &swap).unwrap();
        let later = attempt.player_decision_view(0);
        assert_eq!(later.resource_access_count(0, "silk"), copies);
        assert_eq!(later.resource_access_count(0, "wine"), 0);
        assert!(later.quick_deals(0).is_empty());
        if copies == 2 {
            v.apply(
                0,
                &Action::Improve {
                    unit: builder,
                    improvement: plant,
                },
            )
            .unwrap();
        }
    }
    g.apply(0, &swap).unwrap();
    assert_eq!(g.resource_access_count(0, "silk"), 1);
    assert_eq!(g.exportable_luxuries(0).of(silk), 0);
    assert_eq!(g.resource_access_count(0, "wine"), 1);
}
