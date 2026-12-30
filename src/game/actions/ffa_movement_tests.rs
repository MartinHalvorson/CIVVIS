//! A purchase can defend immediately, but operations need movement.
//! Exercise the menu, the player's copy and direct commands on both seats.

use super::*;
use crate::setup::{BaseRuleset, TurnStructure};

const HOME: Pos = (1, 10);
const OTHER: Pos = (6, 10);
const FOE: Pos = (2, 10);

fn board(pid: usize, profile: Option<DuelTrades>) -> (Game, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        seat_cheat_levels: (0..3).map(|seat| (seat, 0)).collect(),
        ..GameOptions::new(3, 36, 20, 42_452, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let first = g.place_city(pid, HOME, None);
    let second = g.place_city(pid, OTHER, None);
    g.place_city(1 - pid, (13, 10), None);
    g.place_city(2, (25, 10), None);
    g.record_contact(0, 1);
    g.players[pid].civics.insert(crate::name!("foreign_trade"));
    g.players[pid].gold = 1000.0;
    g.players[pid].faith = 1000.0;
    g.duel_trades = profile;
    g.turn = 45;
    g.current = pid;
    g.set_fog_memory(true);
    (g, first, second)
}

fn buy(g: &mut Game, pid: usize, city: u32, unit: Name, currency: &str) -> u32 {
    let order = Action::Buy {
        city,
        unit,
        formation: 0,
        currency: currency.into(),
    };
    assert!(
        g.legal_actions_within(pid, ActionFamilies::PURCHASES)
            .contains(&order),
        "{order:?}"
    );
    g.apply(pid, &order).unwrap();
    let ids = g.player_unit_ids(pid);
    assert_eq!(ids.len(), 1);
    ids[0]
}

fn check(g: &Game, pid: usize, order: &Action, legal: bool) {
    for mut copy in [g.clone(), g.player_decision_view(pid)] {
        assert_eq!(
            copy.legal_actions(pid).contains(order),
            legal,
            "menu {order:?}"
        );
        let mark = copy.log.len();
        let result = copy.apply(pid, order);
        assert_eq!(result.is_ok(), legal, "direct {order:?} {result:?}");
        if !legal {
            assert_eq!(copy.log.len(), mark);
        }
    }
}

fn next(g: &mut Game, pid: usize) {
    for _ in 0..g.players.len() {
        g.apply(g.current, &Action::EndTurn).unwrap();
        if g.current == pid {
            return;
        }
    }
    panic!("turn did not return to the buyer");
}

#[test]
fn the_bought_guard_defends_now_and_can_attack_move_or_fortify_next_turn() {
    for pid in [0, 1] {
        for currency in ["gold", "faith"] {
            let (mut g, city, _) = board(pid, Some(DuelTrades::CplFfa));
            if currency == "faith" {
                g.raise_test_chapel(city);
            }
            g.at_war.insert((0, 1));
            g.spawn_test_unit("warrior", 1 - pid, FOE);
            let before = g.city_strength(city);
            let unit = buy(&mut g, pid, city, crate::name!("warrior"), currency);
            assert_eq!(g.units[&unit].moves_left, 0.0);
            assert_eq!(g.units[&unit].pos, HOME);
            assert!(g.city_strength(city) > before);
            let commands = [
                Action::Attack { unit, target: FOE },
                Action::Fortify { unit },
                Action::Move { unit, to: (0, 10) },
            ];
            for action in &commands {
                check(&g, pid, action, false);
            }
            next(&mut g, pid);
            assert!(g.units[&unit].moves_left > 0.0);
            for action in &commands {
                check(&g, pid, action, true);
            }
        }
    }
}

#[test]
fn a_bought_shooter_waits_even_with_an_attack_remaining() {
    let (mut g, city, _) = board(0, Some(DuelTrades::CplFfa));
    g.at_war.insert((0, 1));
    g.spawn_test_unit("warrior", 1, FOE);
    let unit = buy(&mut g, 0, city, crate::name!("slinger"), "gold");
    let shot = Action::Ranged { unit, target: FOE };
    assert!(g.units[&unit].attacks_left > 0);
    assert!(!g.legal_unit_strike_actions(0).contains(&shot));
    check(&g, 0, &shot, false);
    next(&mut g, 0);
    check(&g, 0, &shot, true);
}

#[test]
fn buying_a_builder_preserves_charges_and_waits_for_movement() {
    let (mut g, city, _) = board(1, Some(DuelTrades::CplFfa));
    let unit = buy(&mut g, 1, city, crate::name!("builder"), "gold");
    let charges = g.units[&unit].charges;
    assert!(charges > 0);
    let step = Action::Move { unit, to: (0, 10) };
    check(&g, 1, &step, false);
    next(&mut g, 1);
    assert_eq!(g.units[&unit].charges, charges);
    check(&g, 1, &step, true);
}

#[test]
fn buying_and_then_transferring_a_trader_each_take_a_turn_for_either_seat() {
    for pid in [0, 1] {
        let (mut g, city, other) = board(pid, Some(DuelTrades::CplFfa));
        let unit = buy(&mut g, pid, city, crate::name!("trader"), "gold");
        let transfer = Action::TransferTrader { unit, city: other };
        let straight = Action::TradeRoute { unit, city: other };
        let returning = Action::TradeRoute { unit, city };
        assert_eq!(g.units[&unit].moves_left, 0.0);
        assert!(g.can_establish_trade_route(pid, city, other));
        check(&g, pid, &straight, false);
        check(&g, pid, &transfer, false);
        next(&mut g, pid);
        check(&g, pid, &straight, true);
        check(&g, pid, &transfer, true);
        g.apply(pid, &transfer).unwrap();
        assert_eq!(g.units[&unit].pos, OTHER);
        assert_eq!(g.units[&unit].moves_left, 0.0);
        assert!(g.can_establish_trade_route(pid, other, city));
        check(&g, pid, &returning, false);
        let mut restored: Game = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        assert_eq!(restored.duel_trades, Some(DuelTrades::CplFfa));
        check(&restored, pid, &returning, false);
        assert_eq!(restored.active_routes(pid), 0);
        next(&mut restored, pid);
        check(&restored, pid, &returning, true);
        restored.apply(pid, &returning).unwrap();
        assert_eq!(restored.active_routes(pid), 1);
        assert!(!restored.units.contains_key(&unit));
    }
}

#[test]
fn other_profiles_keep_their_purchase_and_stationary_trader_rules() {
    for profile in [None, Some(DuelTrades::Ppl), Some(DuelTrades::RoyalRumble)] {
        let (mut g, city, other) = board(0, profile);
        let unit = buy(&mut g, 0, city, crate::name!("trader"), "gold");
        assert!(g.units[&unit].moves_left > 0.0);
        g.apply(0, &Action::TransferTrader { unit, city: other })
            .unwrap();
        assert_eq!(g.units[&unit].moves_left, 0.0);
        check(&g, 0, &Action::TradeRoute { unit, city }, true);
    }
}

/// A live board carries the lobby's CPL terms as well, and reports a waiting
/// Trader with no movement. Its route must stay legal: with the profile alone
/// deciding, no seat of a filmed table opened one all game (2026-12-29).
#[test]
fn a_waiting_trader_on_a_live_cpl_board_can_open_its_route() {
    for pid in [0, 1] {
        let (mut g, _, second) = board(pid, Some(DuelTrades::CplFfa));
        let trader = g.spawn_test_unit("trader", pid, HOME);
        g.units.get_mut(&trader).unwrap().moves_left = 0.0;
        let route = Action::TradeRoute {
            unit: trader,
            city: second,
        };
        assert!(
            !g.legal_actions(pid).contains(&route),
            "the private table waits for movement"
        );

        std::sync::Arc::make_mut(&mut g.host_observed).insert(HOME);
        assert!(g.legal_actions(pid).contains(&route), "seat {pid}");
        g.apply(pid, &route).unwrap();
    }
}
